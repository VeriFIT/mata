---
id: EXP-25
title: Bit-row simulation on real woorpje segments
status: rejected
date: 2026-12-23
base: 907407bfedf03fe064c7030837d402e5c9fe2294 (devel)
related: ["PR #1312"]
tags: [nfa, reduction, simulation, noodlification, performance]
---

# EXP-25: Bit-row simulation on real woorpje segments

## Question

`bit_row_fw_direct_simulation()` stays visible in profiles of z3-noodler on woorpje after PR #1312. Can its refinement
loop get cheaper on the segments that are really reduced there?

## What was tried

- [`flattened-target.patch`](flattened-target.patch): pass the target state to the row-index callback instead of its
  word and bit. This changes both the dense mapping and the one that looks up ranks.
- [`contiguous-union.patch`](contiguous-union.patch): always OR whole a-predecessor rows instead of only their nonzero
  words, and do not build the index of those words.
- Skipping the refinement of states with a single outgoing symbol. This is wrong: the initial rows only compare finality
  and the available symbols, not the targets. The quotients differed on many inputs, so no patch is kept.

## Method

[`capture.patch`](capture.patch) dumps every segment of at least 100 states before its reduction in
`share_per_initial_state()`. A 90 s run of z3-noodler (`cfb3f82f6`) on
`QF_SLIA/20230329-woorpje-lu/track05/05_track_91.smt2` dumped 825 segments with 7 symbols each. 758 of them are reduced
by the bit rows; the other 67, all with more than 256 states, go to the simulation engine and are not measured.

All 758 use the _dense_ mapping: they are far below `BIT_ROW_SIMULATION_DENSE_WORDS`, so the rank lookup is never
reached on woorpje. To cover it, 258 inputs of nfa-bench ([`nfa-bench-inputs.txt`](tools/nfa-bench-inputs.txt)) were
measured too, 79 of which use the ranks. They are the inputs of an earlier dispatch study that the bit rows reduce in
0.05 to 20 ms.

[`replay.cc`](tools/replay.cc) times the kernel alone and hashes the quotient projection. [`ab.py`](tools/ab.py) runs
all binaries on one pinned CPU, reverses their order in every other round and takes the best time per input.
The control is a copy of the base binary.

## Results

No quotient differed from the base. Candidate / base, 8 rounds on woorpje and 6 on nfa-bench:

| Inputs                 | Variant          | Geomean | Median | Total |
| ---------------------- | ---------------- | ------- | ------ | ----- |
| woorpje, dense (758)   | control          | 1.003   | 1.003  | 1.004 |
|                        | flattened target | 1.022   | 1.023  | 1.026 |
|                        | contiguous union | 1.182   | 1.269  | 1.294 |
| nfa-bench, dense (179) | control          | 1.004   | 1.002  | 0.997 |
|                        | flattened target | 0.996   | 1.002  | 1.016 |
|                        | contiguous union | 0.992   | 1.081  | 1.140 |
| nfa-bench, ranks (79)  | control          | 1.004   | 1.004  | 1.001 |
|                        | flattened target | 1.046   | 1.027  | 1.076 |
|                        | contiguous union | 1.015   | 0.963  | 1.287 |

Earlier runs without a control, on a different CPU for each binary, put the flattened target anywhere from 2% faster to
3% slower on the same woorpje inputs. Differences of this size need the pinned setup.

## Reproducing

In a clean checkout of the recorded base, with `EXP` the absolute path of this directory and `ALB` a checkout of
automata-lib-bench with its submodules. The subshell stops at the first patch or build that fails, so no binary gets the
name of another variant:

```sh
export OUT="$PWD/.tmp/exp25"
(
set -e
mkdir -p "$OUT/dumps"
build() {
  nix develop --command bash -c "cmake -S . -B build/exp25 -DCMAKE_BUILD_TYPE=Release &&
    cmake --build build/exp25 --target libmata --parallel 4 &&
    g++ -std=c++23 -O3 -Iinclude -I3rdparty/simlib/include -Isrc -Ibuild/exp25/include '$EXP/tools/replay.cc' \
      build/exp25/src/libmata.a -lpthread -o '$OUT/$1'"
}
build base
cp "$OUT/base" "$OUT/control"
for variant in flattened-target contiguous-union; do
  git apply "$EXP/$variant.patch"
  build "$variant"
  git apply --reverse "$EXP/$variant.patch"
done
sed "s#^#$ALB/benchmarks/nfa-bench/#" "$EXP/tools/nfa-bench-inputs.txt" > "$OUT/nfa-bench.txt"
python3 "$ALB/scripts/cpu_slots.py" --cpus 1 --memory 4 python3 "$EXP/tools/ab.py" "$OUT/nfa-bench.txt" 3 6 \
  base="$OUT/base" control="$OUT/control" flattened="$OUT/flattened-target" contiguous="$OUT/contiguous-union"
)
```

For the woorpje inputs, build z3-noodler against Mata with `capture.patch`, run it on the instance above with
`MATA_DUMP_SEGMENTS="$OUT/dumps"`, list the dumps in a file and pass it to `ab.py` with 5 repeats and 8 rounds.

## Conclusion

Keep the loop as it is. Without the index of nonzero words, the total time grows by 14 to 29%. On woorpje the typical
input gets slower too; on nfa-bench the geometric mean stays within 2% of the base, so there the index pays off mainly
on the inputs that take the longest. The flattened target is slower on woorpje and with ranks, and gains nothing on the
dense nfa-bench inputs. Changing how a row is addressed is not where the time goes; revisit with a change that avoids
refinements or unions altogether.
