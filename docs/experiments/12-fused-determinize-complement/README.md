---
id: EXP-12
title: Fused NFA complement through a hand-rolled classical determinization
status: rejected
date: 2026-12-11
base: 954c4e12bc040f94b3d983877fa64f22067be0de (devel)
related: ["#802", "#726"]
tags: [nfa, complement, determinization, four-russians]
---

# EXP-12: Fused NFA complement through a hand-rolled classical determinization

## Question

Can a fused subset construction (`determinize_complement()`, finality inverted at macrostate creation and missing
symbols routed to one accepting sink) replace the `determinize().trim().complement_deterministic()` pipeline of
`complement_classical()` and make NFA complementation faster?

## What was tried

[`candidate.patch`](candidate.patch) (`git format-patch` against the recorded base) adds `determinize_complement()`
to `src/nfa/complement.cc` and calls it from `complement_classical()` for nondeterministic input. The construction
replicates the merge-loop idiom of `get_word_from_complement()`: `SynchronizedExistentialSymbolPostIterator` over the
macrostate's posts merged with the sorted `symbols`, `std::unordered_map<StateSet, State>` for discovered subsets,
finality assigned at discovery (accepting iff the subset contains no original final state), and one lazily created
accepting sink for symbols of `symbols` without a transition. Symbols outside `symbols` are dropped, matching
`determinize()` restricted to `symbols`. A final pass then reproduces the sizes of the trimmed pipeline: it computes
co-accessibility of the non-final macrostates, collapses the dead macrostates into the sink and renumbers the rest
in one pass (the `"collapse"` behaviour of #802 item 3, always on).

Left out of #802 to isolate the fusion itself: the selectable `"keep"`/`"collapse"` policy through the
`ParameterMap` (item 3) and sharing the merge loop with `get_word_from_complement()` (item 2). The rvalue DFA
overload of item 1 was already on the base. The correctness of the fused construction was verified before
reverting: the full Release test suite passed (700/702, 2 skipped, 6,181,234 assertions, ~133 s), including the
filtered `mata::nfa::complement*` (127 assertions) and `mata::nfa differential*` (1,429,234 assertions) cases. The
revert decision is purely about performance.

The patch is the measured candidate, recovered from the jj operation log: its `src/nfa/complement.cc` (blob
`2abba9f51a39`) is the snapshot of the candidate checkout taken after the last edit, and the file stayed unchanged
until the revert, through the library build, the test run and the A/B. It builds at the recorded base with
`just cpp build-lib release`. The first version of this record archived an earlier draft from the same checkout,
which did not compile.

## Method

Per-instance interleaved A/B, 4 rounds, one process per invocation, pinned CPU (`taskset --cpu-list 2`), 30 s timeout.
Both arms run the same `tools/probe_one.cc` probe linked against two `libmata.a` builds of the recorded base: the
candidate build with `candidate.patch` applied and the plain base build. Each round measures `candidate`, `parent`,
and a duplicate-parent control arm (`parent-control`, same binary as `parent`) to separate noise from signal. The
corpus is the 66-file list `tests-integration/inputs/single-automata.input.in` (the `@NFA-bits` automata of the
integration tests) plus two random NFAs from `tools/probe_synthetic.cc` (`60:200:5` and `5000:40000:10`
states:transitions:symbols, seed 42). Instances timing out on both arms are excluded as DNF-both.

The raw rows of the measured run are in [`tools/ab2-results.tsv`](tools/ab2-results.tsv); the tables below
regenerate from them, aggregates included:

```sh
cd docs/experiments/12-fused-determinize-complement
python3 tools/analyze_ab2.py tools/ab2-results.tsv
```

## Results

Medians over 4 rounds. On the 9 comparable instances above 1 ms on the parent, the duplicate-parent control sits at
0.94–1.01 of `parent`, so the candidate ratios there are signal, not noise. On the instances of 8–80 µs, timer
resolution and process start-up noise spread the control over 0.40–1.22; their candidate ratios are not meaningful
one by one.

Overall over the 62 instances that finished on both arms:

| metric                       | value            |
| ---------------------------- | ---------------- |
| total time (candidate)       | 0.7145 s         |
| total time (parent)          | 0.0965 s         |
| overall ratio                | **7.41× slower** |
| per-instance median ratio    | 1.52× slower     |
| per-instance geomean ratio   | 1.66× slower     |
| instances faster than parent | 8 of 62          |

The slowest instances dominate: the six instances above 8 ms on the parent are all 7.5–8.9× slower and account for
88% of the total parent time and 97% of the total candidate time.

| instance                                     | candidate |   parent | ratio |
| -------------------------------------------- | --------: | -------: | ----: |
| `automata/b-armc-incl-hard/aut1.mata`        | 128.24 ms | 14.48 ms | 8.86× |
| `automata/b-armc-incl-medium-hard/aut2.mata` | 119.31 ms | 13.59 ms | 8.78× |
| `automata/b-armc-incl-medium/aut1.mata`      | 126.88 ms | 15.01 ms | 8.45× |
| `automata/b-armc-incl-hard/aut2.mata`        | 118.60 ms | 15.63 ms | 7.59× |
| `automata/b-armc-incl-medium/aut2.mata`      |  73.66 ms |  9.72 ms | 7.58× |
| `automata/b-armc-incl-medium-hard/aut1.mata` | 123.30 ms | 16.39 ms | 7.52× |

DNF on both arms (pre-existing determinization blow-ups, not caused by the candidate):
`b-hand-made-easy/aut1`, `b-param-easy/aut0`, `b-param-easy/aut1`, `b-param-hardest/aut1`, `b-param-hardest/aut2`,
`synth:5000:40000:10`.

### Attribution

The gap is architectural, not an implementation bug in the fused loop. On the hot instance
(`b-armc-incl-hard/aut1`: 434 states → 6,607 macrostates, 2 symbols, 116,979 symbol-transitions), with probes
`tools/probe_stages2.cc` (fused phases) and `tools/probe_stages3.cc` (parent-style classical phases):

| phase (fused, `probe_stages2.cc`)          |     time |
| ------------------------------------------ | -------: |
| `unify_targets()` over all symbol posts    |  0.041 s |
| subset-map hash + `emplace` (116,979 keys) |  0.050 s |
| synchronized posts iteration               | 0.0003 s |

The parent's `determinize()` defaults to `{{"algorithm", "four_russians"}}` (`include/mata/nfa/nfa.hh`), so the
pipeline being replaced does **not** run the classical per-symbol loop at all: the whole `determinize()` call takes
0.0107–0.0138 s on the same instance, and a plain classical loop with no inner timers takes 0.120–0.129 s
(`tools/probe_stages7.cc`, 3 runs) — matching the fused path. That is, the candidate did not speed up the classical
construction; it reimplemented the classical construction to replace a pipeline that actually runs Four Russians.

Four Russians wins through sharing, not through a better inner loop. `FourRussiansDeterminizer` cuts each macrostate
into block patterns (aligned slices of its 64-bit words), caches the posts of each pattern in `EntryTable` and
`PatternMemo`, and unions successors from the cached entries. On the hot instance the 6,607 discovered macrostates
touch 185,152 block patterns but only 1,464 distinct ones — a reuse ratio of ~126× (`tools/probe_stages17.cc`, with
8-state blocks over the input state numbering; the determinizer picks its own block size and renumbers states, so
this approximates its sharing). Replacing the subset table's hashing with the Four Russians chunk-bitmap scheme
alone (`tools/probe_stages15.cc`) still measures 0.092 s vs 0.013 s, so the bitmap hashing alone does not explain
the 9× gap; the win is the sharing plus the hashing together.

Micro-fix candidates probed and rejected: (a) `find` + `emplace` vs `try_emplace` — no difference
(`tools/probe_stages13.cc`, 0.137 vs 0.137–0.141 s); (b) hashing each subset once — `hash_range` over all 116,979
keys costs 0.034 s and full `find()` 0.040–0.043 s (`tools/probe_stages11.cc`, `probe_stages12.cc`), so lookup is
not the bottleneck; (c) replacing the worklist's map-pointer indirection with direct `StateSet*` — noise-level
change to the loop structure, no measurable effect.

## Conclusion

Rejected. A fused complement that reimplements the classical per-symbol subset construction cannot beat the default
pipeline, because the pipeline's `determinize()` already uses the Four Russians construction, which wins by sharing
union work through cached block-pattern entries. No micro-fix closes a ~9× architectural gap.

If a fused complement is ever retried, it has to build on `FourRussiansDeterminizer` itself (invert finality through
its final-state bookkeeping, route missing symbols to the sink at the batched-transition flush point), not on a
hand-rolled classical loop.

## Reproducing

The two `libmata.a` builds come from two checkouts of the recorded base, one with `candidate.patch` applied
(`git am candidate.patch`). The base contains neither this record nor its tools, so point `EXP` at the record in
a checkout that has it (e.g. current `devel`) and take every archived file from there. Each base checkout is the
repository's Release library build:

```sh
nix develop --command just cpp build-lib release   # ~2 min from scratch with 6 jobs, ~10 s incremental
```

The probes link statically without mimalloc (glibc malloc stays in place):

```sh
EXP=/path/to/devel/docs/experiments/12-fused-determinize-complement   # this record, outside both base checkouts
cd "$MATA"   # the base checkout with the patch applied
for probe in probe_one probe_synthetic; do
    nix develop --command g++ -O3 -DNDEBUG -std=gnu++23 -Iinclude -Ibuild/release/g++/include \
        -I3rdparty/simlib/include \
        "$EXP/tools/$probe.cc" \
        build/release/g++/src/libmata.a -o "/tmp/${probe}_candidate"
done
# the same loop in the unpatched base checkout for /tmp/probe_one_parent and /tmp/probe_synthetic_parent
```

The full A/B (62 timed instances × 4 rounds, ~35 min) runs with:

```sh
cd "$MATA"
MATA_DIR="$PWD" PROBE_CAND=/tmp/probe_one_candidate PROBE_PARENT=/tmp/probe_one_parent \
    PROBE_SYN_CAND=/tmp/probe_synthetic_candidate PROBE_SYN_PARENT=/tmp/probe_synthetic_parent \
    ROUNDS=4 TIMEOUT=30 \
    "$EXP/tools/nfa-complement-ab2.sh" > results.tsv
python3 "$EXP/tools/analyze_ab2.py" results.tsv > report.txt
```

The runner records a timeout as `DNF` and a failed probe (non-zero exit or no `ok <seconds>` line) as `FAIL`; the
analyzer drops both from the medians. The recorded run had 816 rows (62 comparable instances × 3 arms × 4 rounds =
744 timing rows + 72 `DNF` rows across 6 DNF instances, no failures).

The full A/B was run once on the recorded base and candidate and was not rerun; all timings above come from that
run. The archived probes were rebuilt against both libraries on 2026-12-14 on a shared, loaded machine (load average
~21 on 32 cores): `probe_one` on `b-armc-incl-hard/aut1` printed `ok 0.040–0.044 434 0` for the base and
`ok 0.297–0.333 434 0` for the candidate (3 runs each, 6.9–7.5× vs the recorded 8.86×), and `probe_stages17.cc`
printed the counts quoted above.
