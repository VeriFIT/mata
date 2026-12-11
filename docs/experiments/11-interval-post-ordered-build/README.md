---
id: EXP-11
title: Fuse ordered interval-post construction with eligibility checks
status: rejected
date: 2026-12-11
base: e5de376e035c7841d766d1a58df8aca0fb608b53 (nftintv-integration)
related: ["PR #1211"]
tags: [intervals, construction, performance]
---

# EXP-11: Fuse ordered interval-post construction with eligibility checks

## Question

`IntervalPostBuilder` accepts overlapping and out-of-order `(interval, target)` pairs. It sorts them, checks whether
their ranges overlap, and then either groups equal/disjoint ranges or runs the general boundary sweep. Can an
optimistic linear construction avoid the sort and separate eligibility scan when the input is already ordered,
without weakening the ordered, disjoint and maximal invariant of published posts?

## What was tried

The candidate in [`candidate.patch`](candidate.patch) handles posts with more than 16 pairs by constructing groups
in input order. Equal-range groups must have ordered targets, and the next range must be disjoint before the current
one is emitted. The first failed check falls back to the unchanged sort/sweep implementation. Small posts always use
the original path because their fallback overhead exceeded the possible gain.

This differs from adding a separate sortedness pre-check: eligibility checks and construction share one pass. An
initial version without the next-label check or small-post threshold was 52% slower on tiny unsorted inputs and 4–6%
slower on overlapping inputs; those are not the results reported below.

## Method

- [`tools/bench.cc`](tools/bench.cc) checks canonical output on shuffled reserved-boundary cases and times sorted,
  unsorted and overlapping posts. The final candidate ran for 8 interleaved repetitions against the base, pinned to
  one CPU. Every entry count matched.
- A temporary counter build classified calls from the transducer noodlification replay in
  [`tools/replay.cc`](tools/replay.cc). Of 153,895 calls over 35 inputs, 145,529 were small, 2,281 used the large
  ordered path, and 6,085 were large fallbacks; the calls contained 936,358 pairs.
- All 35 replay inputs ran for 6 interleaved repetitions with identical noodle counts and structural digests. The
  three inputs taking at least 9 ms then ran for 12 rotated repetitions against both the base and an independently
  linked duplicate base. The duplicate binaries had the same SHA-256.
- The candidate passed the interval C++ tests in Debug: 182,838 assertions in 79 cases, with 77 passes and two skips
  for unavailable QBF/SAT solvers. Formatting reported no changes.
- [`tools/measure.py`](tools/measure.py) retains every repetition and checks output equality;
  [`tools/report.py`](tools/report.py) regenerates the tables below. Raw CSVs are not kept in the repository.

## Results

### Synthetic construction, 8 interleaved repeats

| case             | base median ns | candidate median ns | candidate/base geometric | range         |
| ---------------- | -------------: | ------------------: | -----------------------: | ------------- |
| tiny-sorted      |        4028424 |             4178370 |                   1.0195 | 0.8982–1.0583 |
| tiny-unsorted    |        6929273 |             7131828 |                   0.9987 | 0.8551–1.0400 |
| wide-sorted      |      106758602 |            66718772 |                   0.6297 | 0.5294–0.7740 |
| wide-unsorted    |      124454399 |           126715023 |                   1.0621 | 0.9979–1.3702 |
| overlap-sorted   |      141038637 |           141615536 |                   1.0107 | 0.9929–1.0390 |
| overlap-unsorted |      146325427 |           146378178 |                   0.9925 | 0.9495–1.0061 |

The useful synthetic case is wide sorted input, where avoiding the sort saves 37% geometrically. Wide unsorted input
has one large outlier; its median candidate/base ratio is 1.018 rather than a reproducible 6% regression.

### Heavy replay, 12 rotated repeats

| input | base median ns | duplicate-base median ns | candidate median ns | candidate/base | duplicate/base |
| ----- | -------------: | -----------------------: | ------------------: | -------------: | -------------: |
| t0    |      105743117 |                105393997 |           105818416 |         1.0007 |         0.9967 |
| t1    |      444984293 |                441768503 |           442761090 |         0.9950 |         0.9928 |
| t2    |        9354666 |                  9261826 |             9297464 |         0.9939 |         0.9901 |

| ratio over per-repeat totals | geometric | median | range         |
| ---------------------------- | --------: | -----: | ------------- |
| duplicate-base/base          |    0.9843 | 0.9993 | 0.8118–1.0386 |
| candidate/base               |    0.9932 | 0.9987 | 0.9229–1.0269 |
| candidate/duplicate-base     |    1.0091 | 1.0024 | 0.9608–1.1368 |

The candidate/base median of 0.9987 is a tie with the duplicate-base/base median of 0.9993. Candidate/duplicate-base
moves in the opposite direction. The wider replay's total was 0.74% slower, while its geometric mean over mostly
microsecond inputs appeared faster; neither is evidence of a useful end-to-end improvement.

## Reproducing

Set `$record` to this directory and `$run` to a writable output directory. Use a base checkout at the recorded commit
and a candidate checkout with the patch applied:

```sh
git apply "$record/candidate.patch"
nix develop --command just cpp build-lib release
```

Build the microbenchmark in each checkout, naming the candidate binary `candidate3` to retain the final variant's
place in the experiment series:

```sh
flags='-O3 -DNDEBUG -std=gnu++23 -Iinclude -Ibuild/release/g++/include -I3rdparty/simlib/include -I3rdparty/re2'
nix develop --command g++ $flags "$record/tools/bench.cc" src/nfaintv/delta.cc src/delta-allocator.cc \
    -o "$run/base"  # Use candidate3 in the candidate checkout.
python3 "$record/tools/measure.py" micro --bin-dir "$run" --output "$run/micro.csv" --cpu 14
python3 "$record/tools/report.py" micro "$run/micro.csv"
```

For the replay, link the listed `delta.cc` before `libmata.a` in each checkout. Link the base twice as `base-replay`
and `base2-replay`, and the candidate as `candidate-replay`; the suffix distinguishes them from the microbenchmark:

```sh
nix develop --command g++ $flags "$record/tools/replay.cc" src/nfaintv/delta.cc \
    build/release/g++/src/libmata.a -o "$run/base-replay"  # Likewise base2-replay and candidate-replay.
python3 "$record/tools/measure.py" replay --bin-dir "$run" --output "$run/replay.csv" --cpu 14 \
    --repeats 12 -- "$dump/t0" "$dump/t1" "$dump/t2"
python3 "$record/tools/report.py" replay "$run/replay.csv"
```

The measured `$dump/t0` through `$dump/t2` were the first three transducer calls from one Noodler run on
`QF_SLIA/20230331-transducer-plus/Commutativity/htmlUnescape-trim.smt2` in smt-bench. Generate them in a fresh empty
`$dump` directory. Set `$mata` to a disposable Mata checkout, `$noodler` to a z3-noodler checkout, and `$smt` to an
smt-bench checkout, then apply the temporary, compile-checked dump probe and build Noodler against that Mata source:

```sh
cd "$mata"
git apply "$record/tools/dump-noodlify.patch"
nix develop "$noodler" --command cmake -S "$noodler" -B "$noodler/build/rd" \
    -DCMAKE_DISABLE_FIND_PACKAGE_mata=ON -DFETCHCONTENT_SOURCE_DIR_MATA="$mata"
nix develop "$noodler" --command cmake --build "$noodler/build/rd" --target shell --parallel 4
MATA_DUMP_NOODLIFY="$dump" timeout 15 "$noodler/build/rd/z3" \
    "$smt/QF_SLIA/20230331-transducer-plus/Commutativity/htmlUnescape-trim.smt2"
for t in t0 t1 t2; do test -f "$dump/$t-nft.mata"; done
```

The wider correctness replay added 32 calls from `Duality/htmlEscape-toLower.smt2`, generated the same way with a
20-second timeout and a fresh output directory. Each `tN` names `tN-nft.mata`, zero or more `tN-inK.mata` files and
zero or more `tN-outK.mata` files, as read by `tools/replay.cc`. Remove the probe with `git apply --reverse` after
dumping; it is not part of the candidate or the library change.

Run the candidate correctness check from its checkout:

```sh
nix develop --command just cpp build debug
build/debug/g++/tests/tests '*nfaintv*'
```

## Conclusion

Reject the candidate and keep the canonical builder unchanged. The large synthetic win reaches too few real builder
calls to produce an end-to-end win distinguishable from the duplicate-base control. Published Delta posts retain
their ordered, disjoint and maximal representation; no loose live Delta format is introduced.

Revisit only if profiling of a real producer shows a substantial share of construction in large ordered posts, or if
a producer can provide that shape as a private construction contract without a runtime eligibility scan. A new public
builder API is a separate design decision.

## Side findings

Relaxing maximality alone cannot preserve canonical equality: touching entries with equal targets must still merge.
Allowing overlaps would additionally invalidate single-symbol lookup and the sorted two-post walks used by products
and inclusion. This experiment therefore considered only a loose builder input, not loose published posts.
