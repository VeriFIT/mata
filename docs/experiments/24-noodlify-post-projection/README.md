---
id: EXP-24
title: Epsilon removal, image emptiness and cache hashing after the noodlify projections
status: rejected
date: 2026-12-23
base: 22c2e36d90437e181b9e756a76d785829031d178 (devel)
related: ["PR #1306", "PR #1304"]
tags:
  [
    noodlification,
    transducers,
    epsilon-removal,
    reduction,
    caching,
    performance,
  ]
---

# EXP-24: Epsilon removal, image emptiness and cache hashing after the noodlify projections

## Question

EXP-22 rejected building both projections of a segment transducer in one scan. What about the operations around them:
the EPSILON removal, an emptiness-only answer for `Nft::apply(Nfa)`, and the key built for every interval projection
cache hit?

## Corpus

[`dump.patch`](dump.patch) adds temporary probes that write every segment transducer of `noodlify_for_transducer()`
(`pN.mata`), every of its calls (`tN-*.mata`) and every `Nft::apply(Nfa)` input (`aN-l<L><p|k><jump>-nft.mata` plus
`-nfa.mata`). It is not part of any library change. Build Noodler against a Mata checkout with it applied:

```sh
cd "$noodler"
nix develop --command cmake -S . -B build/rd -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_DISABLE_FIND_PACKAGE_mata=ON -DFETCHCONTENT_SOURCE_DIR_MATA="$mata"
nix develop --command cmake --build build/rd --target shell --parallel 12
```

Both options are needed: the dev shell's installed Mata wins over `FETCHCONTENT_SOURCE_DIR_MATA` on its own, and the
final link then misses new Mata symbols. Run one instance per directory with all three probes set. The measured corpus
comes from all 91 transducer_plus instances and 15 webapp instances (0.3-10 s on devel) of smt-bench at 20 s, eight
instances at a time with an 8 GiB address-space limit each:

```sh
SMT_BENCH=/path/to/smt-bench DUMP_Z3="$noodler/build/rd/z3" \
    python3 tools/dump.py instances.txt 20
```

Only the two families are needed from the SMT-LIB download (QF_SLIA, 32 MB). The result: 75,288 segment transducers
from 82 instances, 6,645 transducer calls, 560 `apply(Nfa)` calls from 37 instances (83 unique). Times below are
single passes over the unique inputs, weighted by their multiplicity, on 12 pinned CPUs; the sums are not per-instance
wall time, and one repeated projection is reused inside a transducer product only when its noodle is alive.

## Stage costs

[`replay.cc`](tools/replay.cc) times each stage per dumped transducer. Across 150,570 projections:

| Stage                   | Total   | Share  |
| ----------------------- | ------- | ------ |
| `project_to()`          | 9.7 s   | 5.4 %  |
| `remove_epsilon()`      | 18.5 s  | 10.4 % |
| `reduce()` (simulation) | 150.2 s | 84.2 % |

71 % of the simulation time goes to calls that shrink the automaton by less than 1 %.
[`reduce-bisimulation.cc`](tools/reduce-bisimulation.cc) compares the simulation quotient with an identical-successor
pre-merge followed by the coarsest bisimulation: 54.9 s, and **the same number of states on every one of the 150,570
projections** (transitions differ, the simulation drops targets simulated by another target of the same post).
That candidate is not part of this record; it is [PR #1306][pr1306].
[`reduce-per-instance.tsv`](tools/reduce-per-instance.tsv) aggregates its per-call rows (call counts, simulation and
bisimulation times, states and transitions) per instance. [`ab1.csv`](tools/ab1.csv) and [`ab2.csv`](tools/ab2.csv)
are its solver A/B runs, analyzed by
[`analyze.py`](tools/analyze.py) (`analyze.py <csv> <timeout>`).

## Candidate results

### Fusing EPSILON removal into the projection

The corpus does not rule this out: **65,316 of the 150,570 explicit projections (43.4 %) contain an EPSILON
transition**. Counting those transitions, rather than comparing only the state counts before and after removal, shows
that fusion remains unevaluated; equal state counts alone could hide removed edges.

The cheaper variant, the in-place rvalue `Nfa::remove_epsilon()` member instead of the copying free function, is in
[`epsilon-inplace.cc`](tools/epsilon-inplace.cc): 150,570 calls, FNV-1a fingerprints of the results identical
(including initial/final domains), and no faster — base 57.45 s, candidate 60.15 s (ratio 1.047), averaged over two
rounds, for `remove_epsilon(project_to(...))` on both levels. This variant is rejected.

### Emptiness-only `Nft::apply(Nfa)`

Noodler's `decision_procedure.cpp` applies an input automaton, then trims, removes EPSILON, reduces and checks
emptiness. On the 560 dumped calls the image is **never empty** (560/560 non-empty), and the whole sequence costs
1.5 s, of which the `apply()` itself is 0.038 s and the final reduction 1.45 s. An emptiness-only product would have
to be exact about a case that never occurs here, and it could skip only 3 % of the sequence.

### Hash-first interval projection cache

[`interval-cache-stages.cc`](tools/interval-cache-stages.cc) instruments `projection()` of `noodlification-intv.cc` on the
same transducers converted with `NftIntv::from_nft`, one `ProjectionCache` per instance, in call order:

| Stage                   | Total   |
| ----------------------- | ------- |
| Scan and trim           | 29.2 s  |
| Key construction        | 2.2 s   |
| Lookup                  | 3.4 s   |
| Copy of a cached result | 0.1 s   |
| Reduction on a miss     | 134.5 s |
| Insert                  | 4.2 s   |

Hits 35,112, misses 115,458. Computing the key during the scan would remove at most 1.3 % of the total; the misses'
reduction is the cost, and on the interval path that reduction uses `nfaintv::reduce()`, not this record's NFA
quotient.

### Exact proof that the simulation cannot change a projection

A pre-check that merges nothing if no two states can be simulation equivalent — keyed by finality, symbol set,
distance to a final state, and a fixpoint of language fingerprints over two random maps on 64 points — proved it for
19,123 calls but only 0.1 s of the 139.8 s of simulation time it measured. States of a large nondeterministic post
collide on every such key, so it is abandoned rather than archived.

## Conclusion

The simulation quotient is the largest measured stage, and [PR #1306][pr1306] addresses it on the explicit path. The
in-place rvalue EPSILON removal, emptiness-only image operation and hash-first cache key are rejected by these
measurements. Projection/EPSILON-removal fusion is not: 43.4 % of the projections have an EPSILON transition, so that
variant needs a separate experiment. The same reduction question is open for the interval path's `nfaintv::reduce()`.

[pr1306]: https://github.com/VeriFIT/mata/pull/1306
