---
id: EXP-16
title: "Simlib simulation engine: byte masks instead of std::vector<bool>"
status: accepted
date: 2026-12-16
base: 0f13cd0daf8fb95c01c2c0c8e5922727ee974a49 (devel)
related: ["#803", "PR #1263", "PR #1264"]
tags: [nft, reduce, simulation, profiling]
---

# EXP-16: Byte masks in the simulation engine

## Question

`SimulationEngine` keeps three reused masks, `remove_mask_`, `internal_split_mask_` and `build_pre_mask_`, as
`std::vector<bool>`. A callgrind profile of `nft::reduce` on `sms2fr/projection/graphemic.mata` (180.7 G Ir, EXP-15
build) attributes 18.5 G Ir (10.2%) to `std::vector<bool>` code inlined into `split()` (15.5 G) and `process_remove()`
(3.0 G): every test or set is a bit address computation plus a read-modify-write of the word. Do byte masks remove that
cost?

## What was tried

The three masks and the `ensure_mask_size`, `build_pre`, `internal_split` and `split` parameters that take them become
`std::vector<char>` (`candidate.patch`, against the base above), so each test or set is a single byte load or store.
The masks are reused for the whole simulation and hold one entry per block or state, so the 8× larger masks are small
next to the automaton.

The one-shot masks in `init()` (`noPreMask`, the per-block `relatedBlocks`) stay `std::vector<bool>`: converting them
as well was measured separately at about −4% (5 of 6 pairs faster) and is not part of this change.

## Method

- Probe: automata-lib-bench `cc-programs/nft-project.cc`, `--keep=1 --then=reduce` on
  `benchmarks/nft/sms2fr/projection/graphemic.mata` of nfa-bench `5cb48345` (the reduce corpus and this input are
  unchanged in automata-lib-bench `master`).
- Base: the EXP-15 tip `3fad9805ab61`, whose tree is the merged `devel` commit above. Candidate: base + the patch.
- Eight interleaved base/candidate pairs, each run on six idle CPUs claimed with automata-lib-bench
  `scripts/cpu_slots.py --cpus 6`.
- Correctness: release unit tests and the 156-instance reduce corpus (`benchmarks/nft/*/reduce/*.mata`, 120 s
  timeout), comparing the states and transitions of every result.

## Results

| pair | base (s) | candidate (s) | change |
| ---- | -------- | ------------- | ------ |
| 1    | 121.81   | 98.03         | −19.5% |
| 2    | 125.97   | 92.93         | −26.2% |
| 3    | 97.09    | 102.37        | +5.4%  |
| 4    | 107.33   | 105.97        | −1.3%  |
| 5    | 114.05   | 98.92         | −13.3% |
| 6    | 105.99   | 98.30         | −7.3%  |
| 7    | 130.03   | 114.28        | −12.1% |
| 8    | 107.19   | 91.34         | −14.8% |

Median run time 110.7 → 98.6 s (−10.9%); median per-pair change −12.7%; 7 of 8 pairs faster. The base runs alone
spread over 97–130 s on this shared machine, so single pairs are noisy; the direction is consistent.

- Release unit tests: 912 test cases, 908 passed, 4 skipped, 6,390,891 assertions, the same as the base.
- Reduce corpus, rerun with both binaries built by `tools/ab.sh` from the base commit above and from it plus the
  patch: no timeouts or failures; states and transitions identical on all 156 instances; total 50.4 s for both (most
  instances take well under a second, so the corpus total does not resolve the change).

## Reproducing

Needs an automata-lib-bench checkout with the `benchmarks/nfa-bench` and `harnesses/automata-program-parser`
submodules, next to this repository or given as `ALB_ROOT`, and the Mata dev shell (`nix develop`) for the compiler
and `pcre2`.

```sh
# Base: a worktree at the base commit. Candidate: this checkout with the patch applied (or the commit that merged it).
git worktree add .tmp/exp16-base 0f13cd0daf8fb95c01c2c0c8e5922727ee974a49
git apply docs/experiments/16-simlib-byte-masks/candidate.patch
for tree in .tmp/exp16-base .; do
  cmake -B "$tree/.tmp/build" -S "$tree" -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTING:BOOL=OFF -DMATA_BUILD_EXAMPLES:BOOL=OFF
done
tools=docs/experiments/16-simlib-byte-masks/tools

# Build .tmp/nft-project-<label> in each tree (each also times two reduce runs).
MATA_ROOT=.tmp/exp16-base "$tools/ab.sh" base
"$tools/ab.sh" candidate

# Interleaved pairs on claimed CPUs; appends to .tmp/ab-pairs.txt.
"$tools/ab-pairs.sh" .tmp/exp16-base/.tmp/nft-project-base .tmp/nft-project-candidate 8

# Reduce corpus with both binaries; compare columns 1, 3 and 4 of the two TSVs.
"$tools/ab-corpus.sh" base .tmp/exp16-base/.tmp/nft-project-base
"$tools/ab-corpus.sh" candidate .tmp/nft-project-candidate
```

## Conclusion

Accepted in `core: +perf Use byte masks in the simulation engine`: a consistent ~11% wall-time reduction on the
largest reduce input with identical results. `process_remove` (52% of the profile, inclusive) and the `init()` counter
setup remain the largest costs; see #803.
