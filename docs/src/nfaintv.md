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

The initial implementation treats operations where intervals pay off separately from the rest. Structural operations
reuse `AutomatonBase`; operations that treat symbols as opaque labels reuse the tested `mata::nfa` implementation through
`AlphabetPartition`.

The partition cuts the intervals of all operands and alphabet arguments at their common boundaries. It numbers the
resulting elementary intervals densely and in symbol order and converts each operand to `mata::nfa::Nfa` over those
numbers. The existing operation runs there. The result is converted back to intervals, merging touching entries with
equal targets.

The partition is exact for these operations: languages and simulation-style state relations are unchanged. Symbol ids
are treated as labels only, so dense numbering does not require expanding a wide interval. EPSILON maps to EPSILON so
the existing epsilon handling remains valid. Result words use the lowest symbol of each elementary interval as their
representative. Alphabet parameters are expressed as interval spans, not as a flat list of symbols.

Operations that read symbol values need interval-specific code. They include printing, parsing, representative-word
generation, and UTF-8 decoding. A word wholly contained in a maximal interval may also be represented as a
`(word_without_last_symbol, interval)` pair, but the first implementation returns concrete representative words.

## NFT interval transitions

`NftIntv` will reuse the interval relation and add NFT levels. An NFT transition is the complete tuple of per-level
labels. It must not be confused with one per-level edge in the delta.

`EPSILON` retains its padding meaning. `DONT_CARE` retains its wildcard meaning and requires the same special treatment
as in `mata::nft`; it cannot be inferred from an ordinary interval.

An identity over a range `[a, b]` means one `x` in that range copied unchanged to every required level. It does not mean
independent choices at each level. Therefore `[a, b] × [a, b]` is **not** an identity.

### First iteration: jumps with `RepeatSymbol`

A jump `q --[a,b]-> r` with `JumpMode::RepeatSymbol` represents the identity over its whole level transition. One `x`
in `[a,b]` is copied to every level the jump covers. Equality across levels is guaranteed because no intermediate state
sits between them. This extends the existing jump meaning and requires no register at the automaton boundary.

Operations that keep jumps as jumps can use alphabet refinement, treating copy edges as a distinct label kind. Operations
that must introduce intermediate states cannot retain this compact encoding by the existing mechanism. Until copy-aware
native implementations exist, those operations widen copy edges one symbol at a time. This costs what current NFTs cost,
not more, but loses the interval compression on those edges. Every operation taking this fallback must be listed in the
module documentation.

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
