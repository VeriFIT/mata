---
id: EXP-19
title: Variants of the automatic minimization in chain composition
status: rejected
date: 2026-12-22
base: 1ed868ce8db0b2ed35bd04fb2bfb94dbad61ce6b (devel)
related: ["PR #1277"]
tags: [chain-composition, minimization, determinization, performance]
---

# EXP-19: Variants of the automatic minimization in chain composition

## Question

`compose_chain(chain, ChainMinimization::Auto)` (PR #1277) builds a trial product first and drops it once it has more
pair arcs than the operands have transitions together; only then it minimizes the operands. Intermediates are
minimized within caps, and a minimized automaton is kept only when it has fewer than 3/4 of the original states, so
minimization means determinization followed by Hopcroft minimization. Do other choices of the trial cap, of the
determinization budget, or of what gets minimized do better?

## What was tried

One reversible patch per candidate, all against the same base:

- [`state-cap-trial.patch`](state-cap-trial.patch): cap the trial product at four times the operand states instead of
  the sum of their transitions.
- [`half-arc-cap.patch`](half-arc-cap.patch): cap the trial product at half the sum of the operand transitions.
- [`no-intermediate-minimization.patch`](no-intermediate-minimization.patch): never minimize the intermediate results,
  only the operands.
- [`determinize-only.patch`](determinize-only.patch): `minimize_within()` returns the determinized automaton without
  Hopcroft minimization.
- [`determinize-only-when-shrinking.patch`](determinize-only-when-shrinking.patch): skip Hopcroft minimization only
  when determinization alone already cut the automaton to at most 3/4 of its states.
- [`budget-1x.patch`](budget-1x.patch): bound the subset construction of a minimization attempt by the number of
  states of the input instead of four times that.

## Method

[`chain-timing.cc`](chain-timing.cc) reads every section of a `.mata` file as one operand of a chain, runs
`compose_chain(operands, Auto)` and `is_lang_empty()` on the result, and reports the best per-call time over three
rounds of batches of at least 5 ms (one round when a batch takes over 2 s), the state and transition counts, the
emptiness answer, and a checksum of the result structure.

[`build.sh`](build.sh) compiles one patched `src/nft/chain.cc` with the compile command CMake recorded for it,
replaces that object in a copy of the release `libmata.a`, and links the harness against it, with mimalloc (the
allocator of the automata-lib-bench drivers). `base` and `control` are byte-identical copies of the same unpatched
binary; `control` measures the noise floor.

Inputs: nfa-bench `8bf41388f78993667623563aa7e4d5e1eeeeb7f6`. `chain_variants.py screen` draws a seeded sample
(`random.Random(19)`) from every file under any `*/composition/<family>/` directory and keeps those the base finishes
within 2 s: 400 pair, 400 `construct_replace` (replace), 200 `transducer_product` (noodlify), 107 sequence files
(120 drawn, 13 dropped).

Timing: two rounds, one process per file and binary, 20 s limit per file, binaries interleaved with the order rotated
per file, best of the two rounds per file. Everything pinned to one CPU claimed by automata-lib-bench's
`scripts/cpu_slots.py`, inside `systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=0`. Ratios are
candidate/base over the files both finished; the base totals are 1.05 s (pair), 1.06 s (replace), 0.16 s (noodlify),
4.44 s (sequence).

## Results

`chain_variants.py analyze` output, geomean/median/p90 of the per-file ratios and the ratio of the totals. No variant
changed the emptiness answer on any file. Where a variant minimizes different operands than the base, the result has
a different state count but denotes the same relation; those files stay in the ratios.

pair (400 files):

| variant                         | geomean | median |   p90 | total |
| ------------------------------- | ------: | -----: | ----: | ----: |
| state-cap-trial                 |   0.962 |  1.003 | 1.021 | 0.962 |
| half-arc-cap                    |   1.006 |  1.003 | 1.023 | 0.976 |
| no-intermediate-minimization    |   1.002 |  1.002 | 1.027 | 0.999 |
| determinize-only                |   0.977 |  1.003 | 1.024 | 1.003 |
| determinize-only-when-shrinking |   1.004 |  1.003 | 1.028 | 0.984 |
| budget-1x                       |   0.989 |  1.004 | 1.023 | 0.994 |
| control                         |   1.000 |  1.001 | 1.025 | 0.993 |

replace (400 files):

| variant                         | geomean | median |   p90 | total |
| ------------------------------- | ------: | -----: | ----: | ----: |
| state-cap-trial                 |   1.012 |  1.018 | 1.040 | 1.001 |
| half-arc-cap                    |   1.846 |  1.017 | 3.985 | 1.023 |
| no-intermediate-minimization    |   1.002 |  1.002 | 1.019 | 1.003 |
| determinize-only                |   1.039 |  1.051 | 1.076 | 1.002 |
| determinize-only-when-shrinking |   1.017 |  1.017 | 1.037 | 1.002 |
| budget-1x                       |   0.957 |  0.999 | 1.014 | 0.789 |
| control                         |   1.001 |  1.002 | 1.016 | 1.001 |

noodlify (200 files):

| variant                         | geomean | median |   p90 | total |
| ------------------------------- | ------: | -----: | ----: | ----: |
| state-cap-trial                 |   1.075 |  1.003 | 1.409 | 1.109 |
| half-arc-cap                    |   0.992 |  1.000 | 1.018 | 0.993 |
| no-intermediate-minimization    |   1.003 |  1.001 | 1.026 | 1.002 |
| determinize-only                |   0.812 |  0.808 | 0.939 | 0.836 |
| determinize-only-when-shrinking |   0.952 |  0.966 | 1.005 | 0.973 |
| budget-1x                       |   0.998 |  0.998 | 1.016 | 0.998 |
| control                         |   1.000 |  1.000 | 1.017 | 1.002 |

sequence (107 files):

| variant                         | geomean | median |    p90 |  total |
| ------------------------------- | ------: | -----: | -----: | -----: |
| state-cap-trial                 |   0.996 |  1.009 |  1.087 |  1.025 |
| half-arc-cap                    |   0.988 |  0.988 |  1.016 |  1.002 |
| no-intermediate-minimization    |   2.155 |  0.959 | 83.949 | 16.998 |
| determinize-only                |   1.889 |  1.032 | 10.945 |  6.158 |
| determinize-only-when-shrinking |   1.020 |  1.007 |  1.054 |  1.018 |
| budget-1x                       |   1.277 |  1.009 |  2.806 |  5.274 |
| control                         |   1.003 |  1.002 |  1.022 |  1.008 |

Reading, per candidate:

- **state-cap-trial**: 1.075 geomean and 1.109 total on noodlify (p90 1.409), `consumerproducer-data_k7` 9.3x slower
  (6 ms -> 54 ms). The small pair gain does not compensate.
- **half-arc-cap**: 1.846 geomean on replace, worst files 4.3x slower; a cap tighter than the sum of the operand
  transitions throws away products that would have been cheap.
- **no-intermediate-minimization**: neutral on pair, replace and noodlify, but 17x the total time on sequence and one
  file over the 20 s limit; `n-robot_k12` 802x (3 ms -> 2.4 s), `evasion-unary_k12` 767x, `burns_k10` 588x.
  Minimizing the intermediates is what keeps the rmc sequences small.
- **determinize-only**: 0.812 geomean on noodlify, but 1.889 geomean and 6.2x the total time on sequence
  (`evasion-unary_k12` 770x, `burns_k10` 58x), and 1.039 geomean on replace. Hopcroft minimization is not the
  expensive part; the unreduced deterministic intermediates are.
- **determinize-only-when-shrinking**: 0.952 geomean on noodlify, everything else within the 1-2% band of the
  control. A real but small gain, not worth an extra rule in `minimize_within()`.
- **budget-1x**: 0.789 total on replace (the `symbol_from_end` files fail the subset construction early instead of
  exploring four times their states), but 5.3x the total time on sequence (`evasion-unary_k12` 764x, 4 ms -> 3.4 s):
  there the larger budget is what lets a minimization succeed at all.

## Reproducing

Build `libmata.a` at the recorded base (`cmake -B build/release/g++ -DCMAKE_BUILD_TYPE=Release
-DCMAKE_EXPORT_COMPILE_COMMANDS=ON`, then `cmake --build build/release/g++ --target libmata`). In the dev shell:

```sh
export MATA_ROOT=$PWD MIMALLOC=<path to libmimalloc.a>
D=$PWD/docs/experiments/19-chain-auto-variants
W=$PWD/.tmp/exp-19; mkdir -p "$W/bin"
"$D/build.sh" base "$W/bin/base"
cp "$W/bin/base" "$W/bin/control"
for p in "$D"/*.patch; do
  n=$(basename "$p" .patch)
  "$D/build.sh" "$n" "$W/bin/$n"
done
export CHAIN_CORPUS=<nfa-bench>/benchmarks/nft CHAIN_WORK="$W" CHAIN_CPU=<cpu to pin to>
python3 "$D/chain_variants.py" screen
cd <automata-lib-bench>
python3 scripts/cpu_slots.py --cpus 1 --memory 8 -- \
  systemd-run --user --scope --quiet -p MemoryMax=8G -p MemorySwapMax=0 \
  python3 "$D/chain_variants.py" time
python3 "$D/chain_variants.py" analyze
```

`screen` rewrites the input lists from the corpus, so no hand-merged file list is needed. `time` starts from an empty
`out/` directory, so rerunning it cannot mix timings of two runs. `analyze` prints the tables above. The raw TSVs of the
quoted run are in `.tmp/chain-auto/exp-work/out/` of the measurement checkout, one file per sample, binary and round.

## Conclusion

Keep `Auto` as merged. The trial cap on the sum of the operand transitions, the 4x determinization budget, and
minimizing intermediates all earn their place: each removal loses one to two orders of magnitude on some family.
Skipping Hopcroft minimization after a shrinking determinization gains about 5% on noodlify only; revisit that one
if noodlify-like chains become the dominant workload, and measure it against the sequence family before adopting it.

## Side findings

The `symbol_from_end` replace files are the one family where a smaller determinization budget helps consistently, so
a budget that adapts to failed attempts elsewhere in the chain could still pay. Every candidate preserved the
emptiness answer on all 1,107 measured files; the candidates are performance changes, not semantic ones.
