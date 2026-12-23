---
id: EXP-22
title: Fused construction of both transducer projections in noodlify_for_transducer
status: rejected
date: 2026-12-23
base: 23149004556a481c669548a45c6f098eaae18565 (devel)
related: ["PR #1302"]
tags:
  [
    noodlification,
    transducers,
    projection,
    epsilon-removal,
    reduction,
    performance,
  ]
---

# EXP-22: Fused construction of both transducer projections in noodlify_for_transducer

## Question

`noodlify_for_transducer()` builds, for every segment transducer, its input and output projections. The explicit
version in `noodlification.cc` (`TransducerElements`) computes
`nfa::reduce(nfa::remove_epsilon(nft::project_to(transducer, level).to_nfa_move()))` once per level; the interval
version in `noodlification-intv.cc` scans the transducer once per level in `projection()`. Is it faster to scan the
transducer once and build both projections together?

## What was tried

- [`explicit-fusion.patch`](explicit-fusion.patch): a private `projections()` in `noodlification.cc` scans every
  level-0 state once, pairs each level-0 edge with the level-1 edges after it, and writes the symbol of each level into
  its own NFA (a level-0 jump writes its symbol into both). Both NFAs are trimmed, closed under EPSILON when they
  have it, and reduced. No `project_to()`, no intermediate NFT.
- [`explicit-fusion-pre-reduce.patch`](explicit-fusion-pre-reduce.patch): the same, reducing before EPSILON removal,
  as the interval `reduced_projection()` does.
- [`interval-fusion.patch`](interval-fusion.patch): `projection(transducer, level)` becomes `projections(transducer)`
  with two `IntervalPostBuilder`s filled in one scan; each projection then goes through the unchanged
  `ProjectionCache` and `reduced_projection()`.

## Method

[`tools/explicit.cc`](tools/explicit.cc) contains the base formula (public API) and a copy of the candidate. It first
checks language equality of both projections on 300 random two-level transducers (2-13 state pairs, out-degree 1-3,
EPSILON rate 0-45 %), then times six random transducers, base and candidate interleaved over three rounds, and prints
the projections' state counts. `-DPRE_REDUCE` selects the pre-reduce variant.

[`tools/interval.cc`](tools/interval.cc) includes the patched `noodlification-intv.cc` and the base `projection()`
extracted from the unpatched file into the same anonymous namespace, so both run in one binary. It warms the
`ProjectionCache` and then times cache hits, which are the common case in Noodler, over five rounds. It checks that
base and candidate agree on languages and state counts.

Both run pinned to one CPU against a release `libmata.a` of the base.

## Results

Explicit, [`explicit-fusion.patch`](explicit-fusion.patch) (mean per call, both projections):

| Transducer (state pairs, degree, EPSILON rate) | Base ms | Candidate ms | Ratio | States base / candidate |
| ---------------------------------------------- | ------- | ------------ | ----- | ----------------------- |
| 20, 2, 0.0                                     | 0.0410  | 0.0340       | 0.828 | 18/16 / 17/16           |
| 20, 2, 0.2                                     | 0.0538  | 0.0521       | 0.968 | 18/17 / 18/17           |
| 200, 2, 0.0                                    | 0.4187  | 0.3577       | 0.854 | 157/164 / 164/164       |
| 200, 2, 0.2                                    | 1.1466  | 1.2294       | 1.072 | 150/155 / 158/155       |
| 2000, 2, 0.0                                   | 6.6593  | 6.7356       | 1.011 | 1573/1589 / 1591/1589   |
| 2000, 3, 0.1                                   | 151.55  | 264.82       | 1.747 | 1891/1865 / 1874/1865   |

The pre-reduce variant was slower still: ratio 1.281 on (20, 2, 0.2), 1.407 on (200, 2, 0.2) and 1.837 on
(2000, 3, 0.1); the EPSILON-free rows match the first variant.

Without EPSILON the candidate saves up to 17 % on small transducers and nothing on the largest one; with EPSILON it
loses, increasingly with size. EPSILON removal dominates and depends on the shape of its input: `project_out()`
merges projected states into retained ones and drops states that cannot reach a final state, so the base hands
`remove_epsilon()` a smaller automaton, while the candidate's direct NFAs keep the level-0 states as they are. The
reduced results also differ in state count (same languages), so Noodler would see differently shaped automata.

Interval, [`interval-fusion.patch`](interval-fusion.patch) (cache hits, both projections; identical results):

| Transducer (state pairs, degree, EPSILON rate) | Base ms | Candidate ms | Ratio |
| ---------------------------------------------- | ------- | ------------ | ----- |
| 20, 2, 0.0                                     | 0.02251 | 0.02188      | 0.972 |
| 20, 2, 0.2                                     | 0.02334 | 0.02417      | 1.036 |
| 200, 2, 0.0                                    | 0.30387 | 0.29640      | 0.975 |
| 200, 2, 0.2                                    | 0.40168 | 0.39655      | 0.987 |

The second scan costs nothing measurable; the cache key and lookup, and on a miss the reduction, dominate.

The explicit candidate passed the transducer noodlification tests (`mata::nfa::SegNfa::noodlify_for_transducer*`,
`seg_nfaintv::*`: 14 passed, 1 skipped, 32,067 assertions).

## Reproducing

Build a release `libmata.a` of the base, then from the repository root (inside `nix develop`):

```sh
EXP=docs/experiments/22-noodlify-projection-fusion
FLAGS="-O3 -DNDEBUG -std=gnu++23 -Iinclude -Ibuild/release/g++/include -I3rdparty/simlib/include"
LIBS="build/release/g++/src/libmata.a $(find /nix/store -maxdepth 3 -name libmimalloc.a | head -1) -lpthread -latomic"
g++ $FLAGS "$EXP/tools/explicit.cc" $LIBS -o explicit
g++ $FLAGS -DPRE_REDUCE "$EXP/tools/explicit.cc" $LIBS -o explicit-pre-reduce
taskset --cpu-list 3 ./explicit
taskset --cpu-list 3 ./explicit-pre-reduce

T=$(mktemp -d)
sed -n '/^NfaIntv projection(const NftIntv& transducer, const Level level) {/,/^}/p' \
    src/applications/strings/noodlification-intv.cc > "$T/base-projection.inc"
cp src/applications/strings/noodlification-intv.cc "$T/"
(cd "$T" && patch --strip=4 < "$OLDPWD/$EXP/interval-fusion.patch")
g++ $FLAGS -I"$T" -Isrc/applications/strings "$EXP/tools/interval.cc" $LIBS -o interval
taskset --cpu-list 3 ./interval
```

Use the `libmimalloc.a` that `build/release/g++/tests/CMakeFiles/tests.dir/link.txt` names if several exist.

## Conclusion

Rejected. Building the projections is not where the time goes: the explicit fusion saves a few percent of
construction and loses more in EPSILON removal, and the interval fusion stays within noise (0.97-1.04). Work on this step should
target `remove_epsilon()` and `reduce()` of the projections, not their construction. A direct `Nft::apply(Nfa)`
product was considered too but not tried: `apply()` already calls `compose()` in `CompositionMode::Auto`, which races
both directions, and there is no measured Noodler input showing a gap.
