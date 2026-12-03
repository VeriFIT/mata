# Interval automata {#nfaintv}

This document records the design of interval-labelled automata in Mata. The NFA implementation is in the `mata::nfaintv`
module. The NFT module and register-labelled transitions described below are later work.

## Symbol intervals

A transition label is an `Interval{lo, hi}`, where both bounds are inclusive. A singleton is `[a, a]`. The labels of one
state are **sorted**, **disjoint**, and **maximal**:

- every interval is non-empty, `lo <= hi`, and has at least one target;
- consecutive entries satisfy `hi_i < lo_{i+1}`;
- if `hi_i + 1 == lo_{i+1}`, their target sets differ.

Consequently, every transition function has one canonical representation. `EPSILON` is represented only by the singleton
`[EPSILON, EPSILON]` and is never joined to an ordinary interval, even if the targets match and the intervals touch.
Insertion and removal split overlapping entries, fill or clear the affected range, and merge adjacent entries with equal
targets. Post lookup for a single symbol uses the entry containing it rather than exact-key equality.

`NfaIntv` stores these posts in `nfaintv::Delta`, which satisfies `DeltaLike`. It therefore reuses the structural
operations of `AutomatonBase`, including reachability, trimming, emptiness, distances, and structural equality. A symbol
interval counts as one transition label, not as a batch of independent transitions.

## Operations through alphabet refinement

Structural operations reuse `AutomatonBase`. The products (`product()`, `intersection()`, `is_intersection_empty()`)
and the antichain inclusion and equivalence run natively on the intervals (see below). The other operations treat
symbols as opaque labels and reuse the tested `mata::nfa` implementation through `AlphabetPartition`.

The partition cuts the intervals of all operands and alphabet arguments at their common boundaries. It numbers the
resulting elementary intervals densely and in symbol order and converts each operand to `mata::nfa::Nfa` over those
numbers. The existing operation runs there. The result is converted back to intervals, merging touching entries with
equal targets.

The partition is exact for these operations: languages and simulation-style state relations are unchanged. Symbol ids
are treated as labels only, so dense numbering does not require expanding a wide interval. EPSILON maps to EPSILON so
the existing epsilon handling remains valid. Result words use the lowest symbol of each elementary interval as their
representative. Alphabet parameters are expressed as interval spans, not as a flat list of symbols.

### Native products and antichain inclusion

The product walks the two posts of a pair as two sorted interval lists; every overlap of two entries is one product
transition. Symbols from `first_epsilon` up move one side only, and an entry holding `first_epsilon` is clipped on each
side. The emptiness check walks the same overlaps and stops at the first pair final in both.

The antichain inclusion is mata's search with one change. For a node `(p, S)`, each entry of the post of `p` is cut
into pieces on which the targets of the macrostate `S` do not change. The posts of `S` are read forward once over the
entries of `p`, and neighbouring pieces with equal successors are one piece. An entry that every overlapping entry of
`S` covers is a single piece, which is the common case for minterm alphabets.

Each overlap and each piece stands for its symbols. On the expanded automaton, mata finds every symbol after the first
one subsumed by it. Pairs and nodes are therefore discovered in mata's order: the products are mata's products of the
expanded automata, state numbers included, and witnesses and counterexamples are mata's, with the lowest symbol of the
overlap or piece. The tests check this exactly.

### Measured performance

The table compares the library implementation with `mata::nfa` on 3403 automata-lib-bench instances (every fifth
`z3-noodler-intersect` instance). Runs use a release build with 60 s and 4 GiB per process. Product-state counts and
inclusion verdicts agree everywhere they finish. Entry ratios are totals for the inputs. Time ratios compare total
operation time, before (through the partition) and after (native). The one-time conversion from `Nfa` to `NfaIntv` is
excluded because the operand already exists in either form.

| family               | input entries | intersection, partition | intersection, native | inclusion, partition | inclusion, native |
| -------------------- | ------------: | ----------------------: | -------------------: | -------------------: | ----------------: |
| automata-inclusion   |         0.942 |                   1.373 |                1.099 |                1.039 |             0.855 |
| bool-comb-cox        |         1.000 |                   1.472 |                1.096 |               21.784 |             1.180 |
| email-filter         |         0.244 |                   1.962 |                0.454 |                3.435 |             0.420 |
| bool-comb-ere        |         0.303 |                   1.677 |                0.916 |                2.397 |             0.921 |
| bool-comb-intersect  |         0.040 |                   1.650 |                0.952 |                4.930 |             1.327 |
| z3-noodler-intersect |         0.240 |                   3.286 |                0.450 |                1.416 |             0.360 |

There are no differing outcomes. Through the partition, every operation was slower than mata: converting operands and
results cost more than the saved loop iterations. Natively, the character-code families (`email-filter`,
`z3-noodler-intersect`) are 2.2–2.8× faster than mata, as in the EXP-10 prototype. The minterm families
(`automata-inclusion`, `bool-comb-cox`) have almost no symbol runs. There an interval entry holds one symbol in 24
bytes against mata's 16, the product takes about 10% longer, and the emptiness check of its result 15% longer. The
`bool-comb-cox` and `bool-comb-intersect` inclusions take under 4 ms in total, so their ratios are noise-level.
Determinization and the other operations still run through the partition.

Raw data and a reproducible harness are in `tests-integration/src/nfaintv/`; run `bench-nfaintv` through `run.py` and
summarize with `analyze.py`. The summaries are retained in `.tmp/nfaintv-bench/summary.md` (partition) and
`.tmp/nfaintv-bench-native/summary.md` (native) in the working checkout used for this implementation.

Operations that read symbol values need interval-specific code. They include printing, parsing, representative-word
generation, and UTF-8 decoding. A word wholly contained in a maximal interval may also be represented as a
`(word_without_last_symbol, interval)` pair, but the first implementation returns concrete representative words.

## NFT interval transitions

`NftIntv` will reuse the interval relation and add NFT levels. An NFT transition is the complete tuple of per-level
labels. It must not be confused with one per-level edge in the delta.

`EPSILON` retains its padding meaning. `DONT_CARE` retains its wildcard meaning and requires the same special treatment
as in `mata::nft`; it cannot be inferred from an ordinary interval. Conversion preserves an explicit `DONT_CARE` as a
separate singleton: adjacent ordinary intervals do not absorb it, just as they do not absorb `EPSILON`. During NFT
partition conversion it is reserved separately from all elementary intervals.

An identity over a range `[a, b]` means one `x` in that range copied unchanged to every required level. It does not mean
independent choices at each level. Therefore `[a, b] × [a, b]` is **not** an identity.

### First iteration: jumps with `RepeatSymbol`

A jump `q --[a,b]-> r` with `JumpMode::RepeatSymbol` represents the identity over its whole level transition. One `x`
in `[a,b]` is copied to every level the jump covers. Equality across levels is guaranteed because no intermediate state
sits between them. This extends the existing jump meaning and requires no register at the automaton boundary.

Dense refinement of an NFT label is sound only when the operation preserves each logical copy as one edge and does not
need copy-versus-pair synchronization. Copy and plain intervals would use separate refinement domains shared by all
operands; overlapping copy intervals would first be split into elementary intervals. The operation must preserve that
kind and interval association when it is mapped back. The generic concrete algorithms do not offer that guarantee.

The first implementation therefore operates directly on intervals for structural operations, nondeterministic union,
trim, and other symbol-blind algorithms. Every symbol-aware operation uses the exact widening fallback (`to_nft()`),
runs the existing NFT operation, and merges the result with `from_nft()`. This includes **product/intersection,
determinization/minimization, general composition and application, complement, inclusion/equivalence/universality,
level insertion inside a copy span, and semantic NFA flattening**. Widening costs what the existing per-symbol NFT
representation costs, potentially exponential alphabet expansion, and can destroy the interval representation's key
advantage. It is a correctness fallback, not the performance implementation.

For example, product tracks a pending jump symbol in intermediate states, and determinization tracks partially consumed
jumps. Mapping those separate edges back as independent interval choices would accept `(a,b)` where only `(x,x)` is
allowed. Likewise, treating a copy and an explicit two-edge pair as different dense labels would wrongly reject their
`(x,x)` intersection. Native copy-aware code is required to avoid the fallback for these operations.

### Measured cost of the fallback

`tests-integration/src/nftintv/bench-nftintv.cc` times both representations on seeded two-level NFTs (200 states per
level; automata-lib-bench has no NFT inputs). Results are structurally identical to `mata::nft` in every case.

| workload                                          | label entries, intv / nft | intersection | compose | union |
| ------------------------------------------------- | ------------------------: | -----------: | ------: | ----: |
| random per-symbol targets, 16 symbols             |                      1.00 |         1.63 |    1.10 |  1.58 |
| character classes and identity jumps, 256 symbols |                      0.04 |         1.24 |    1.87 |  0.14 |

Time columns are intv / nft. Union is native and symbol-blind, so it gains from the 25× fewer entries. Intersection and
composition widen, run Nft, and merge back, so they always cost at least the Nft operation plus two conversions; on
character classes the interval form only saves memory between operations. Native copy-aware product and composition
are the prerequisite for any time gain on these operations.

## Next iteration: registers scoped to a level transition

To preserve copies through intermediate states, add an **intra-NFT-transition register** (a _level-transition register_).
It is written when a level reads a symbol, readable by later levels of the same NFT transition, and cleared at level 0.
It does not persist across the word.

This is not a general register automaton. General register automata keep values across a whole input word, have different
complexity and closure properties, and would need separate algorithms. The proposed register is only a succinct encoding
inside a regular, finite-alphabet NFT. Expanding it per symbol remains a correct fallback.

### Representation

The copy belongs in the transition label, next to the interval, not in a reserved symbol value. There is no family of
mystery symbols such as "same as level 0". A label has a small binding tag:

- `Write(k)`: read a symbol from the label interval and store it in slot `k`;
- `SameAs(k)`: require the symbol stored in slot `k` earlier in the same level transition;
- plain interval: no binding;
- `Map(k, delta)`: read `x` from slot `k` and emit `x + delta`, with a signed offset.

The interval is the domain; the tag describes the function of the stored symbol. Composition checks provenance: a label
requiring slot `k` must have a preceding writer of that slot in the same level transition. A jump with `RepeatSymbol` is
the special case where no register has to be stored because the jump carries the whole tuple.

Offsets are motivated by Noodler's `toLower` and `toUpper`, which need `x + c` mappings. This is the useful
symbolic-transducer generalisation, not a justification for general register automata. Native copy-aware composition,
application, projection, and unwinding are candidates for later implementation; the expansion fallback stays available.

## Naming

**NFT transition** or **level transition** means the complete tuple across levels. **Per-level edge** means one edge in
the transition relation. **Intra-NFT-transition register** means the register scoped to that tuple. These terms are used
rather than "tuple-scoped register", which was less precise, or "transition-scoped register", which was ambiguous.
