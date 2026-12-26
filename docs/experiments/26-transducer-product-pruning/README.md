---
id: EXP-26
title: Skipping useless states in the compositions of transducer noodlification
status: rejected
date: 2026-12-26
base: 50b9aca46b71231f4e7188f270ab21e0599a7680 (devel)
related: ["PR #1332"]
tags: [transducers, composition, noodlification, performance]
---

# EXP-26: Skipping useless states in the compositions of transducer noodlification

## Question

`transducer_product()` in `src/applications/strings/noodlification.cc` composes with
`CompositionNormalization::Trim`. The fast composition then races a forward and a backward construction, and trims the
one that finishes first. Either can build many times more states than the trim keeps. Does z3-noodler get faster if the
composition finds out in advance which pairs of states are useless and never builds them?

## What was tried

Both patches add `CompositionMode::FastNoJumpPruned` and use it only in `transducer_product()`. After the race has built
2^16 states, a backward search from the pairs of final states collects the pairs of zero-level states that can reach a
final pair while reading the same word on the synchronization levels. The construction then skips the other pairs. The
search ignores the other levels, so it keeps a superset of the useful pairs. Its work is limited to about eight steps
per state that the race may build: the limit is checked only between two pairs, so the last pair can exceed it.

- [`forward.patch`](forward.patch) prunes the forward construction.
- [`backward.patch`](backward.patch) prunes the backward construction, which usually wins the race anyway. The result is
  then more often the very same automaton as without pruning.

## Method

- **Compositions:** [`capture.patch`](capture.patch) writes the operands of every composition of `transducer_product()`,
  and [`compose.cc`](tools/compose.cc) replays them (best of three runs, fingerprint of the result).
- **Solver:** a private z3-noodler tree (`bb20cb551a1e`), linked with the base Mata and with each patched one, on
  `QF_SLIA/20230331-transducer-plus` of smt-bench. [`solver.py`](tools/solver.py) counts user instructions and CPU time,
  and [`analyze.py`](tools/analyze.py) compares the variants.
  - All 91 files with one seed and a 150 s limit.
  - Eight values of `smt.random_seed` with a 400 s limit, on the three files whose outcome changed most in an earlier
    run.

The base and the forward variant ran interleaved. The backward variant ran afterwards on the same machine, so its CPU
times are less comparable than its instructions: on `Equivalence/htmlUnescape-escapeString`, with the same search and
instructions within 0.4 %, its CPU time is 28 % higher.

## Results

### Correctness

No solver answer differs. [`fuzz.cc`](tools/fuzz.cc) compared 100,000 random compositions with the plain one, with the
limits lowered so that the search always runs: no relation differs with either patch. The unit tests pass with either
patch (955 test cases, 4 of them skipped).

### Single compositions

The compositions captured from two files of the directory `Duality`:

| Variant                     | escapeString-htmlUnescape, seed 0 | htmlUnescape-escapeString, seed 4 |
| --------------------------- | --------------------------------: | --------------------------------: |
| Compositions                |                                31 |                                12 |
| base                        |                            1.73 s |                            4.95 s |
| base, second run            |                            1.81 s |                                   |
| forward                     |                            1.08 s |                            1.32 s |
| backward                    |                            0.62 s |                            1.59 s |
| Identical results, forward  |                           23 / 31 |                            9 / 12 |
| Identical results, backward |                           31 / 31 |                           12 / 12 |
| CPU time of the solver run  |                              34 s |                             108 s |

The gain comes from six large compositions, which get 2 to 13 times faster. Forward pruning also makes some others up
to 13 times slower (0.02 s to 0.31 s).

These compositions take only about 5 % of the solver's CPU time. In a flat `perf` profile, all composition code takes
19 % and 28 % of the two runs, but the rest are compositions outside `transducer_product()`, which the patches do not
touch.

### Solver

Final checks count all runs; instructions and CPU time only the runs that both variants solve.

| Runs                      | Variant  |   Solved | Final checks | Instructions | CPU time |
| ------------------------- | -------- | -------: | -----------: | -----------: | -------: |
| 91 files, one seed        | forward  | 76 -> 76 |   426 -> 428 |        1.086 |    1.073 |
| 91 files, one seed        | backward | 76 -> 76 |   426 -> 429 |        1.009 |    1.001 |
| 3 files, eight seeds (24) | forward  | 18 -> 17 |   246 -> 298 |        1.226 |    1.132 |
| 3 files, eight seeds (24) | backward | 18 -> 18 |   246 -> 249 |        0.966 |    1.013 |

- **Forward** often returns a differently built automaton, and the solver then searches differently: in 15 of the 17
  seeded runs that both solve. On `Duality/escapeString-htmlUnescape` it needs 2.2 times the instructions, on
  `Duality/htmlUnescape-escapeString` 0.83 times.
- **Backward** changes the search in 6 of 18 runs. It neither solves more nor saves CPU time.

One seed misled in an earlier run: forward pruning seemed to cut `Duality/htmlUnescape-escapeString` from 293 s to 88 s.
Over eight seeds, the base takes 104-336 s there and forward pruning 99-262 s.

## Reproducing

At the base revision, inside `nix develop`. `EXP` is the absolute path of this directory, and `OUT` an existing empty
directory. This builds the libraries and the harnesses and runs the fuzzer. The harnesses have to link mimalloc: with
the allocator of glibc, the base takes about twice the time in the table.

```sh
(
set -e
cmake -S . -B build/exp26 -G Ninja -DCMAKE_BUILD_TYPE=Release
library() {
    cmake --build build/exp26 --target libmata --parallel 8
    cp build/exp26/src/libmata.a "$OUT/libmata-$1.a"
}
harness() { g++ -std=c++23 -O3 -DNDEBUG -Iinclude -Ibuild/exp26/include -I3rdparty/simlib/include "$@" "$mimalloc"; }
library base
mimalloc=$(grep --only-matching '/[^ ]*/libmimalloc[^ ]*\.a' build/exp26/build.ninja | head --lines=1)
test -f "$mimalloc"
harness -DMODE=Auto "$EXP/tools/compose.cc" "$OUT/libmata-base.a" -o "$OUT/compose-base"
git apply "$EXP/capture.patch"
library capture
git apply --reverse "$EXP/capture.patch"
for variant in forward backward; do
    git apply "$EXP/$variant.patch"
    library "$variant"
    harness -DMODE=FastNoJumpPruned "$EXP/tools/compose.cc" "$OUT/libmata-$variant.a" -o "$OUT/compose-$variant"
    cp src/nft/composition.cc "$OUT/composition.cc"
    sed --in-place 's/INITIAL_DIRECTION_BUDGET{size_t{1} << 16}/INITIAL_DIRECTION_BUDGET{1}/
        s/SEARCH_WORK_PER_STATE{8}/SEARCH_WORK_PER_STATE{100000}/' src/nft/composition.cc
    library "$variant-forced"
    harness "$EXP/tools/fuzz.cc" "$OUT/libmata-$variant-forced.a" -o "$OUT/fuzz-$variant"
    cp "$OUT/composition.cc" src/nft/composition.cc
    git apply --reverse "$EXP/$variant.patch"
    "$OUT/fuzz-$variant" 100000
done
)
```

Build z3-noodler once per library, `$OUT/z3-<library>`: either relink its `shell` target with that `libmata.a`, as was
done here, or configure it with `-DCMAKE_DISABLE_FIND_PACKAGE_mata=ON -DFETCHCONTENT_SOURCE_DIR_MATA=<patched Mata>`.
With `FILES` set to the directory `formulae/QF_SLIA/20230331-transducer-plus` of smt-bench:

```sh
while read -r name seed; do
    mkdir "$OUT/$name"
    CAPTURE_COMPOSITIONS="$OUT/$name" "$OUT/z3-capture" model=false "smt.random_seed=$seed" "$FILES/Duality/$name.smt2"
    for variant in base forward backward; do
        "$OUT/compose-$variant" "$OUT/$name"/*.mata > "$OUT/$name-$variant.tsv"
    done
done <<< $'escapeString-htmlUnescape 0\nhtmlUnescape-escapeString 4'

SOLVERS=("base=$OUT/z3-base" "forward=$OUT/z3-forward" "backward=$OUT/z3-backward")
export CPUS=2,3
find "$FILES" -name '*.smt2' | sort | "$EXP/tools/solver.py" "$OUT/all-files.tsv" 150 0 "${SOLVERS[@]}"
printf "$FILES/%s.smt2\n" Duality/{escapeString-htmlUnescape,htmlUnescape-escapeString} \
    Equivalence/htmlUnescape-escapeString |
    "$EXP/tools/solver.py" "$OUT/seeds.tsv" 400 0,1,2,3,4,5,6,7 "${SOLVERS[@]}"
"$EXP/tools/analyze.py" "$OUT/all-files.tsv"
"$EXP/tools/analyze.py" --files "$OUT/seeds.tsv"
```

`solver.py` needs `perf` in `PATH`, with access to user-space counters.

## Conclusion

Rejected. The search does what it should, but the compositions of `transducer_product()` are too small a part of the
solver's time to pay for about 300 more lines in the library. Worth revisiting if they dominate the time on many files,
and then only in the backward form, which returned the same automaton for every captured composition.

A change that alters the structure of the result, even with the same relation, has to be measured over several values of
`smt.random_seed`. One run per file shows mostly the luck of the search.
