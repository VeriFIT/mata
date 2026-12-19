---
id: EXP-17
title: Flat hash tables for the macrostates of the classical subset construction
status: partially adopted # Mata's own linear-probing table in every subset construction; no external library
date: 2026-12-19
base: 0f13cd0daf8f (devel)
related: []
tags: [determinization, hash-tables, dependencies, performance]
---

# EXP-17: Flat hash tables for the macrostates of the classical subset construction

## Question

`determinize_classical()` kept its macrostates as the keys of a `std::unordered_map<StateSet, State>`: one heap
node per macrostate, a pointer chase per lookup. Is a flat (open-addressing) table faster, and should Mata take one
from a library, Boost.Unordered (`boost::unordered_flat_set`) or `ankerl::unordered_dense`, instead of its own
linear-probing tables (four Russians' set table, `bdd.cc`, `post-by-words.hh`, `post-workspace.hh`)?

The question came from a Rust port of the same function, which was 16% faster than Mata (geometric mean). A C++ copy
of the port's design (macrostates in an arena, an `(id, hash)` table, the transitions of a macrostate collected and
moved into the result at once) explained half of that.

## What was tried

All variants keep the macrostates in an arena `std::vector<StateSet>` indexed by the result state, store
`(id, hash)` entries in the table and look keys up in the arena ([`tools/harness.cc`](tools/harness.cc)):

| variant     | table                                                                                          |
| ----------- | ---------------------------------------------------------------------------------------------- |
| `a_std`     | `std::unordered_set` with transparent hash and equality                                        |
| `a_lin_buf` | linear probing, at most half full (Mata's pattern), 16-byte slots                              |
| `a_boost`   | `boost::unordered_flat_set` 1.91, `find()` then `insert()`                                     |
| `a_boost1`  | the same with its heterogeneous `insert()`: one probe for hit and miss                         |
| `a_ankerl`  | `ankerl::unordered_dense::set` 5.4.0, `find()` then `insert()`                                 |
| `a_lin`     | `a_lin_buf` without collecting the transitions of a macrostate                                 |
| Mata change | `MacrostateTable` in `determinize.cc` (now `utils::InternTable`): linear probing, 8-byte slots |

The hash is Mata's `std::hash<StateSet>`, which ends in `hash_mix()`, so the libraries are told it avalanches.

## Method

- Inputs: 3,523 `.mata` files sampled from automata-lib-bench's nfa-bench per family (seed 1), loaded with
  mintermization, trimmed, written as flat files; 2,333 are not deterministic, 2,132 of those determinize within
  10 s, 1,311 of those take at least 0.1 ms ([`tools/ab.py`](tools/ab.py) `dump`).
- Timing: GCC 16.2, `-O3 -DNDEBUG`, mimalloc 3.5.3 in every binary. Each input runs every variant, pinned to one
  core, in an order rotated per input; median of up to 200 runs within 0.3 s. A byte-identical second copy of the
  base build is the A/A control ([`tools/ab.py`](tools/ab.py) `time`).
- Correctness: every variant and the Mata change give the identical DFA, numbering included, on all 2,132 inputs.
  C++ unit tests (Release): 913 test cases, 909 passed, 4 skipped.

## Results

Geometric means of per-input time ratios; `sum` is the ratio of total times.

**The Mata change** against its base, 1,311 inputs, by the number of macrostates:

| macrostates | inputs | change/base | control | sum   |
| ----------- | ------ | ----------- | ------- | ----- |
| < 1k        | 979    | 0.996       | 1.000   | 1.000 |
| 1k–10k      | 282    | 1.006       | 0.999   | 1.014 |
| 10k–100k    | 45     | 0.987       | 1.000   | 1.016 |
| 100k–1M     | 4      | 0.636       | 0.915   | 0.635 |
| ≥ 1M        | 1      | 0.511       | 0.988   | 0.511 |

The 24 heaviest inputs of 1k–100k, rerun 5 times each: 1.002 (sum 1.003, control 0.996). The input with 3.9 M
macrostates takes 2.38 s instead of 3.95 s and peaks at 603 MiB instead of 691 MiB. On deterministic inputs (300, the
DFAs of the inputs above), not filling an internal map nobody asked for makes the DFA fast path 0.839 (median 0.925,
sum 0.796, control 1.000).

**The tables**, all in the harness, 400 inputs, relative to `a_lin_buf`:

| variant    | all (400) | ≥ 100 ms (44) |
| ---------- | --------- | ------------- |
| `a_std`    | 1.015     | 1.020         |
| `a_boost`  | 1.015     | 1.003         |
| `a_boost1` | 1.036     | 1.005         |
| `a_ankerl` | 1.021     | 0.994         |
| `a_lin`    | 1.037     | —             |

On the inputs with at least 100k macrostates, seconds (median of 5–15 runs; `base` and `change` are Mata):

| macrostates | base  | change | `a_boost` | `a_ankerl` | `a_lin_buf` |
| ----------- | ----- | ------ | --------- | ---------- | ----------- |
| 3,892,277   | 3.951 | 2.381  | 2.439     | 2.291      | 2.276       |
| 951,892     | 0.965 | 0.583  | 0.531     | 0.537      | 0.574       |
| 217,456     | 0.051 | 0.024  | 0.023     | 0.020      | 0.028       |
| 153,589     | 0.080 | 0.063  | 0.056     | 0.056      | 0.062       |
| 136,433     | 0.045 | 0.038  | 0.034     | 0.032      | 0.037       |

## Conclusion

- Node-based tables (`std::unordered_map`, `std::unordered_set`) are what costs on large DFAs; any flat table cuts
  the time by a third to a half from about 100k macrostates on. Below that, the table does not matter (±2%).
- The libraries are not worth a dependency here: on most inputs they are 1.5–3.6% slower than Mata's linear probing,
  on 100k–1M macrostates 7–28% faster, on 3.9 M macrostates equal (ankerl) or 7% slower (Boost). Boost would be
  a new dependency of every consumer (the Python wheel, the Rust crate, WebAssembly, z3-noodler); ankerl would be a
  vendored header for a gain on a narrow band of inputs.
- Every harness variant, `a_std` included, ran about 5% faster than the same code compiled into `libmata.a`
  (`a_std`/Mata 0.948 with the node-based table). The "design" half of the Rust port's lead was mostly this
  difference in code generation, not the table or the result buffering: compare variants within one binary.

Worth revisiting if Mata adopts Boost (or a flat map) for other reasons.

## Follow-up: the other subset constructions

The table became `mata::utils::InternTable` (`src/intern-table.hh`): it numbers distinct keys densely in insertion
order, keeps them in a vector and indexes them with 8-byte `(id, hash)` slots. It replaced the node-based maps keyed
by sets of states in `nfaintv` determinization and `get_word_from_complement()`, `Nfa::get_word_from_complement()`,
`lang_difference()` (two tables of subsets and one of their id pairs, instead of two `std::unordered_set`s and a map
of pointer pairs), `nft::determinize()`, the NFT complement's jump-aware determinization and `Ta::determinize()`.
The public `subset_map` parameters stay `std::unordered_map`s, filled only when requested.

[`tools/ops.cc`](tools/ops.cc) times each operation; [`tools/ops_ab.py`](tools/ops_ab.py) screens and times the
change against its base (base: the classical construction already on the table above). `compl_word` and
`intv_word` make every state final and complete the automaton with a final sink, so that the search for a rejected
word explores the whole subset construction; `ta_det` determinizes random tree automata, as there is no tree
automata corpus. The run recorded here also took the 44 inputs with at least 10k macrostates for the first four
modes. Results identical (checksum) on every job; 1,311 jobs:

| operation (`ops` mode)                            | jobs | change/base | control | sum   |
| ------------------------------------------------- | ---- | ----------- | ------- | ----- |
| `nfa::algorithms::determinize_classical` (`det`)  | 241  | 0.966       | 1.001   | 0.980 |
| `nfaintv::determinize` (`intv_det`)               | 238  | 1.000       | 0.998   | 1.000 |
| `Nfa::get_word_from_complement` (`compl_word`)    | 220  | 0.949       | 1.001   | 0.976 |
| `NfaIntv::get_word_from_complement` (`intv_word`) | 216  | 0.970       | 1.002   | 0.979 |
| `nfa::lang_difference` (`lang_diff`)              | 115  | 0.943       | 0.995   | 0.957 |
| `nft::determinize` (`nft_det`)                    | 114  | 0.934       | 1.006   | 0.914 |
| `nft::complement` (`nft_compl`)                   | 136  | 0.989       | 0.998   | 0.986 |
| `ta::Ta::determinize` (`ta_det`)                  | 31   | 0.996       | 0.999   | 0.983 |

The first build of `InternTable` was 17% slower than `std::unordered_map` on one `compl_word` input, which looks up
far more often than it inserts (583k lookups, 4.5k macrostates): GCC called `insert()` out of line (callgrind: 35 M
more instructions of 596 M). Moving the insertion out of line left it 12% slower; forcing the lookup inline
(`[[gnu::always_inline]]`) made it equal, and the table above is of that build. It also made `det` 3.4% faster than
the first, local `MacrostateTable`.

Not adopted, because no effect: the two `std::unordered_map`s keyed by `std::vector<State>` in NFT composition
(merging generated states with equal flat posts, and sharing round-end states) on 704 compositions of
nfa-bench's NFT composition files (`compose`, `compose_nj`: 0.992 and 1.000; control 0.999 and 1.003). Left as
they were: `reduce_residual_with()` iterates and splices its map, `reduce_residual_after()` reads the public
`subset_map`, and the marker DFA of `applications::strings::replace` is small.

## Reproducing

Build Mata at the base and at the change (`cmake -B build -DCMAKE_BUILD_TYPE=Release` then
`cmake --build build --target libmata`), and the harness against each, in the dev shell, with
`config.hh` generated from `tests-integration/src/utils/config.hh.in`:

```sh
g++ -std=c++23 -O3 -DNDEBUG -DMATA_BENCH_BUILD_TYPE='"Release"' -I. -Iinclude -Ibuild/include \
  -Itests-integration/src/utils -I3rdparty/simlib/include -I3rdparty/re2 \
  -isystem <boost-1.91>/include -isystem <unordered_dense-5.4.0>/include \
  docs/experiments/17-subset-construction-flat-tables/tools/harness.cc tests-integration/src/utils/utils.cc \
  build/src/libmata.a <mimalloc>/lib/libmimalloc.so -o harness-base
tools/ab.py dump <automata-lib-bench>/benchmarks/nfa-bench/benchmarks/nfa data ./harness-base
tools/ab.py time data tables.json mata=./harness-base:bench lin=./harness-base:a_lin_buf \
  boost=./harness-base:a_boost boost1=./harness-base:a_boost1 ankerl=./harness-base:a_ankerl std=./harness-base:a_std
tools/ab.py time data change.json base=./harness-base:bench base2=./harness-base2:bench \
  change=./harness-change:bench
```

`harness-base2` is a byte copy of `harness-base`. The `dfa` mode determinizes each input first and times the DFA
fast path.

For the follow-up, build [`tools/ops.cc`](tools/ops.cc) the same way against each build of Mata (it also needs
`utils.cc`) and run
`tools/ops_ab.py data <automata-lib-bench>/benchmarks/nfa-bench/benchmarks ops.json base=./ops-base base2=./ops-base2
change=./ops-change`.
