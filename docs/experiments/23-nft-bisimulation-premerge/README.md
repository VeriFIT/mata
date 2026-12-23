---
id: EXP-23
title: Forward bisimulation as the pre-merge of NFT reduction
status: rejected
date: 2026-12-23
base: 22c2e36d90437e181b9e756a76d785829031d178 (devel)
related: ["PR #1302", "PR #1278"]
tags: [transducers, reduction, bisimulation, simulation, performance]
---

# EXP-23: Forward bisimulation as the pre-merge of NFT reduction

## Question

`nft::reduce()` (`reduce_by_merge_and_simulation()` in `src/nft/operations.cc`) first merges states with identical
successors (`identical_successor_classes()` with levels), then quotients by simulation. PR #1302 made NFA reduction
run the coarsest forward bisimulation before the simulation, because bisimulation also merges equivalent cycles,
which identical successors cannot, and so shrinks the input of the expensive simulation. Does the same help NFTs?

## What was tried

[`nft-bisimulation-premerge.patch`](nft-bisimulation-premerge.patch) replaces the identical-successor classes in
`reduce_by_merge_and_simulation()` with the coarsest forward bisimulation: a level-aware copy of the signature
refinement that PR #1302 moved to `src/nfa/bisimulation-internal.hh`, whose initial partition is (level, finality)
instead of finality. Every identical-successor class lies within one bisimulation class, so the simulation sees an
automaton that is never larger. There is no gate: it runs on every input.

## Method

[`tools/reduce-probe.cc`](tools/reduce-probe.cc) times `nft::reduce()` of the first NFT of a `.mata` file (best of
three rounds, each at least 5 ms of repeated calls) and prints an FNV-1a fingerprint of the result over states,
levels, initial and final states and ordered posts. [`tools/build.sh`](tools/build.sh) links it once against the
release `libmata.a` of the base and once with the patched `operations.cc`, compiled by the exact command from
`compile_commands.json`, in front of that archive. [`tools/ab.py`](tools/ab.py) runs both binaries on every input in
rotating order, each run pinned to a free CPU, with a 20 s timeout. [`tools/analyze.py`](tools/analyze.py) takes the
fastest time per input over the repeats and compares the fingerprints. A control pair (the base binary twice) gives
the noise floor.

Inputs, from [nfa-bench](https://github.com/VeriFIT/nfa-bench):

- the 156 NFTs that z3-noodler reduces (`benchmarks/nft/*/reduce/`), five repeats;
- the 2,014 NFT projection inputs (`benchmarks/nft/*/projection/`), three repeats; 8 of them exceed 20 s with both
  binaries.

The machine was shared (load average 25-45 on 32 CPUs); the control shows what that costs.

## Results

Ratios candidate/base of the summed times (total) and of the per-input times (geometric mean):

| Inputs                   | Count | Candidate total | Candidate geomean | Control total | Control geomean |
| ------------------------ | ----: | --------------: | ----------------: | ------------: | --------------: |
| Noodler reduce, all      |   156 |           1.008 |             0.854 |         1.010 |           0.999 |
| Noodler reduce, >= 0.1 s |    21 |           1.016 |             1.017 |         1.010 |           1.002 |
| Projection, all          | 2,006 |           1.014 |             1.090 |               |                 |
| Projection, >= 0.1 s     |    26 |           1.014 |             1.034 |               |                 |

The 0.1 s rows count inputs whose base takes at least 0.1 s.

- Every result is identical to the base's, on all 2,162 inputs that finished: on these corpora, bisimulation merges
  nothing that identical successors and simulation do not already merge.
- The large inputs are within noise or slightly slower: the extra signature refinement costs time without making
  the simulation measurably cheaper (merge counts were not recorded).
- The geometric mean of the Noodler corpus improves only through tiny inputs: the `length_overapprox` transducers
  gain up to 45x (`Commutativity-htmlUnescape-trim-length_overapprox-17`: 19.9 ms -> 0.4 ms), presumably because
  bisimulation collapses cycles before the simulation. Their absolute gain is below 60 ms per input.
- On the projection corpus, the geometric mean worsens by 9 %. Most of its inputs reduce in microseconds; not
  profiled, but the bisimulation's setup (predecessor lists, signatures) is the likely fixed cost.

With the patch, the whole unit test suite passes: 945 test cases (941 passed, 4 skipped), 6,781,861 assertions.

## Reproducing

From the repository root at the revision that adds this record (it changes only `docs/`, so the library is the
base's), inside `nix develop`, with an nfa-bench checkout:

```sh
EXP=docs/experiments/23-nft-bisimulation-premerge
NFA_BENCH=${NFA_BENCH:?path to a VeriFIT/nfa-bench checkout}
OUT=${OUT:-$(mktemp -d)}
find "$NFA_BENCH/benchmarks/nft" -path '*/reduce/*.mata' | sort > "$OUT/reduce.list"
find "$NFA_BENCH/benchmarks/nft" -path '*/projection/*.mata' | sort > "$OUT/projection.list"
just cpp::build release
"$EXP/tools/build.sh" "$OUT/bin"
mkdir -p "$OUT/control" && cp "$OUT/bin/base" "$OUT/control/base" && cp "$OUT/bin/base" "$OUT/control/candidate"
for r in 1 2 3 4 5; do
    "$EXP/tools/ab.py" "$OUT/bin" "$OUT/reduce-$r" "$OUT/reduce.list"
    "$EXP/tools/ab.py" "$OUT/control" "$OUT/control-$r" "$OUT/reduce.list"
done
for r in 1 2 3; do "$EXP/tools/ab.py" "$OUT/bin" "$OUT/projection-$r" "$OUT/projection.list"; done
for min in 0 0.1; do
    "$EXP/tools/analyze.py" --min-seconds "$min" "$OUT"/reduce-{1..5}
    "$EXP/tools/analyze.py" --min-seconds "$min" "$OUT"/control-{1..5}
    "$EXP/tools/analyze.py" --min-seconds "$min" "$OUT"/projection-{1..3}
done
```

`CPUS` (default `2,3`) chooses the CPUs `ab.py` pins to and `TIMEOUT` (default 20) its per-run limit; the numbers
above used six CPUs. The test suite with the patch links the test objects of the same build with the overlay object:

```sh
cd build/release/g++/tests
bash -c "$(sed "s| -o tests | $OUT/bin/operations.o -o $OUT/tests-candidate |" CMakeFiles/tests.dir/link.txt)"
"$OUT/tests-candidate"
```

## Conclusion

Rejected. Unlike NFA reduction (PR #1302), where bisimulation shrank large regular-expression automata before an
expensive simulation, the large NFTs measured here gain nothing from it, so on them bisimulation only adds work.
PR #1302's gate (at least 2^20 state-transition pairs, mostly deterministic posts) would
not select the inputs that gain, which are small. Worth revisiting only with a corpus of large NFTs whose reduction
the simulation dominates and where identical successors leave equivalent cycles, or with a cheap test that predicts
such cycles.

PR #1278 uses a separate NFT bisimulation for the results of Full composition, where it replaces the simulation
instead of preceding it; this record does not cover that use.
