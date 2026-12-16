---
id: EXP-15
title: "Simlib simulation engine: arena for Block allocations and split scratch reuse"
status: accepted
date: 2026-12-16
base: 38c52032d7531354297c2b889ad3034f2d81adb2 (devel)
related: ["#803"]
tags: [nft, reduce, simulation, allocator, profiling]
---

# Simlib simulation engine: arena for Block allocations

## Motivation

A full callgrind profile of `nft::reduce` (via `nft-project --then=reduce`) on
`apertium/graphemic.mata` (4.03 M transitions, ~140 k states) at base
`38c52032` showed, out of 180.15 G Ir:

| bucket                                               | Ir     | share |
| ---------------------------------------------------- | ------ | ----- |
| `SimulationEngine::split` (with inlined stl headers) | 57.3 G | 31.7% |
| libc `malloc`/`free`                                 | 42.4 G | 23.5% |
| `SimulationEngine::process_remove`                   | 31.8 G | 17.6% |
| `SimulationEngine::init`                             | ~20 G  | ~11%  |

`split` runs 190,512 times; each call allocated a fresh
`std::vector<Block*> modifiedBlocks` and (when a block actually split) a new
`Block` with `new`, only to `delete` it in `~SimulationEngine`. Blocks are
never destroyed while the simulation runs, so the per-split `new`/`delete`
pair is pure allocator traffic.

## Change

`3rdparty/simlib/src/explicit_lts_sim.cc`:

- `Block::Arena`: chunks of 1024 raw `Block` slots; blocks are
  placement-new'd from the chunk the engine owns and destroyed by
  `~Arena`; the engine destructor no longer walks `partition_`. After
  review, `Arena::allocate()` returns a raw slot and `Arena::commit()`
  records it only after the `Block` constructor succeeds, so a throwing
  member allocation cannot lead to double destruction; the chunk is
  released if registration into `chunks_` throws.
- `split()`/`fast_split()` reuse the engine-level scratch
  `modified_blocks_` instead of allocating a vector per call.

## Measurement

Probe `nft-project --keep=1 --then=reduce` on `graphemic.mata`
(see `tools/`), wall time in seconds:

| base   | arena  |
| ------ | ------ |
| 142.43 | 129.31 |
| 153.17 | 104.57 |
| —      | 134.09 |
| —      | 132.48 |

Median 147.80 → 130.90 s (-11%). Peak RSS 5.48 GB → 5.47 GB.

Noodler reduce corpus (`benchmarks/nfa-bench/benchmarks/nft/*/reduce/*.mata`,
156 instances): total time 51.0 → 50.1 s (median of two runs); reduce results
(states/transitions) identical on all 156 instances; the apparent ≥15%
regressions on 0.2–0.4 s instances did not reproduce in interleaved repeats
(5× on the worst case: base median 0.40 s, patched median 0.40 s). Heavy
giella projections, interleaved: `olo_analyser` +3.9% median paired (mixed
signs, noise-dominated), `udm_analyser` -9%.

Release unit tests: 912 test cases, 908 passed, 4 skipped, 6,390,891
assertions passed.

## Reproduction

```sh
cmake -B .tmp/build -S . -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTING:BOOL=OFF -DMATA_BUILD_EXAMPLES:BOOL=OFF
cmake --build .tmp/build --parallel 8 --target libmata
c++ -std=c++23 -O3 -DNDEBUG -g -fno-omit-frame-pointer \
    -I.tmp/build/include -Iinclude -I<HARNESS>/automata-program-parser/src/cpp \
    -I<ALB>/cc-programs -c <ALB>/cc-programs/nft-project.cc -o .tmp/nft-project.o
c++ .tmp/nft-project.o .tmp/build/src/libmata.a -lpcre2-8 -lpthread \
    -o .tmp/nft-project
for i in 1 2 3; do /usr/bin/time -f "%e %M" .tmp/nft-project --keep=1 \
    --then=reduce <ALB-BENCH>/nft/sms2fr/projection/graphemic.mata; done
```

`tools/ab.sh <label> [input]` automates rebuild + 2 timed runs (paths via `ALB_ROOT`, default `../automata-lib-bench`);
`tools/ab-corpus.sh <label> <binary>` runs the 156-instance reduce corpus.

## Conclusion

Accepted and shipped: the allocation share (23.5% of the profile) is the
largest single reduction available without changing the refinement
algorithm. `process_remove` (17.6%) and the `init` counter loop (~11%, hot
line `relatedBlocks[index_[r].block_->index_]` on a bit-indexed
`vector<bool>`) remain the next candidates.
