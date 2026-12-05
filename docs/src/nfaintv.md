# Interval automata {#nfaintv}

This document records the design of interval-labelled automata in Mata. The NFA implementation is in the `mata::nfaintv`
module and the NFT implementation in `mata::nftintv`. The register-labelled transitions described below are later work.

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

## NFA operations and alphabet refinement

Structural operations reuse `AutomatonBase` and the interval post builders. Nondeterministic union, trimming, reversion,
concatenation and epsilon removal run directly on interval posts. The products and antichain inclusion described below
also run natively. Reversal uses a boundary sweep rather than converting every symbol; `Delta::append_shifted()` copies
whole posts and shifts their targets for union and concatenation.

`MacrostatePost` reads the posts of a macrostate as pieces on which the union of targets does not change. Classical
determinization uses one DFA state per distinct target set. It gives mata's classical DFA, including macrostate maps and
discovery callbacks, without enumerating the symbols of a piece. Universality uses the same pieces in the antichain
search. Complement and Brzozowski minimization build on these operations. The default Four-Russians dispatch keeps the
partition-based implementation for nondeterministic inputs, because it is faster on large minterm inputs; already
deterministic inputs still use the native path.

Other operations, including Four-Russians determinization, simulation reduction and Hopcroft minimization, reuse
`mata::nfa` through `AlphabetPartition`. The partition cuts the intervals of all operands and alphabet arguments at
their common boundaries. It numbers the resulting elementary intervals densely and in symbol order and converts each
operand to `mata::nfa::Nfa` over those numbers. The existing operation runs there. The result is converted back to
intervals, merging touching entries with equal targets.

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
A second run measures every operation on a stratified 288-instance ALB subset, with zero differing outcomes. For the
heavy `automata-inclusion` family, determinization takes 0.995× mata's total time, versus 1.09 before, and complement
1.16× versus 1.11 before. Per-instance, small conversion costs remain: the geometric-mean determinization ratio is 1.96.
On character-code `regexps_union`, determinization, complement and minimization improve to 0.78, 0.41 and 0.33× mata's
total time. Universality takes about 1.1× on most families, compared with 10–200× before the native search. Native
union is about 0.97–0.98× on minterm families and 0.37–0.72× on most others. Native reversal remains 1.15–1.43× on
several minterm families, the remaining structural overhead; earlier full widening cost 3–6×. Raw measurements are in
`.tmp/nfaintv-native-ops/summary.md`.

Raw data and a reproducible harness are in `tests-integration/src/nfaintv/`; run `bench-nfaintv` through `run.py` and
summarize with `analyze.py`. The summaries are retained in `.tmp/nfaintv-bench/summary.md` (partition) and
`.tmp/nfaintv-bench-native/summary.md` (native) in the working checkout used for this implementation.

Operations that read symbol values need interval-specific code. They include printing, parsing, representative-word
generation, and UTF-8 decoding. A word wholly contained in a maximal interval may also be represented as a
`(word_without_last_symbol, interval)` pair, but the first implementation returns concrete representative words.

## NFT interval transitions

`NftIntv` reuses the interval relation and adds NFT levels. An NFT transition is the complete tuple of per-level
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

Word queries, epsilon closures, completion, unification, nondeterministic union, concatenation, epsilon removal and
reversal run directly on interval posts. The multiword search is shared with `mata::nft`, with interval-post lookup in
place of per-symbol posts; it no longer widens for each membership query.

Intersection is native as well. A product state is a pair of operand states outside a jump. When a RepeatSymbol jump
starts, the corresponding joint region is explored until the sides again land outside their jumps, intersecting every
interval read within the region. The region becomes one interval product jump. A final intermediate state becomes a
jump to the corresponding final sink. This keeps correlations without storing an interval in an independent chain of
pending-symbol states. Non-default auxiliary-state boundaries use widening. The native product is language-equivalent
to mata rather than structurally identical and can be smaller; `prod_map` covers reachable non-pending pairs.

`AlphabetPartition` numbers common interval classes densely, preserving DONT_CARE and EPSILON. By default, symbols
occurring in jump labels are singleton classes to preserve substitution semantics. Determinization, complement,
inclusion/equivalence/universality and semantic flattening are checked differentially on this refined representation.
Simulation reduction and EPSILON removal use `JumpClasses::Labels` instead, which cuts a jump label like any other
label: both read numbers as opaque labels and copy or merge whole transitions, so a numbered jump keeps standing for
the union of the jumps of the symbols of its class. Projection, level insertion and inversion are native too: they
append canonical interval posts, taking explicit AppendDontCares paths where required. When insertion splits an
original label whose later levels repeat it, that transition uses concrete per-symbol paths rather than losing the
copy correlation. No-jump fast composition runs natively where interval labels reduce entries by at least twofold.

RepeatSymbol composition on synchronization levels `(1, 0)`, `(0, 1)` or `(0, 0)` of operands with one level, or two
levels whose jumps go from level 0 to level 0, without DONT_CARE, runs natively in
`algorithms::compose_identity_jumps()` when an operand has a symbol jump, and so does application of an NFA or a word
to such an NFT. A jump meeting an edge synchronizes on the overlap of the labels; the result keeps a jump over the
levels that hold its symbol, and the projected synchronization only constrains that symbol to the overlap, so no
state remembers a symbol. The result has the tuples of the general composition of the operands with their jumps
unwound. Kept `(0, 0)` synchronization of two two-level operands where the rhs jumps falls back: its copies would be
on non-adjacent levels. General composition, other jumped compositions and GeneratedOnly/Full normalization
of the fast composition remain widened; a narrower pending interval would have to participate in the jump
configuration identity, which is not implemented.

For example, product tracks a pending jump symbol in intermediate states, and determinization tracks partially consumed
jumps. Mapping those separate edges back as independent interval choices would accept `(a,b)` where only `(x,x)` is
allowed. Likewise, treating a copy and an explicit two-edge pair as different dense labels would wrongly reject their
`(x,x)` intersection. Such operations require copy-aware handling, not relabelling alone.

### Measured operation performance

`tests-integration/src/nftintv/bench-nftintv.cc` times both representations on seeded two-level NFTs (200 states per
level; automata-lib-bench has no NFT inputs). The differential tests added with these implementations cover jumps,
DONT_CARE, EPSILON and all jump modes. Results agree in language everywhere; the native product can have fewer states.

Times below are interval / mata. `classes-jumps` contains identity jumps over ranges.

| workload                   | entries | intersection | union | concatenate | revert | membership | reduce | determinize |
| -------------------------- | ------: | -----------: | ----: | ----------: | -----: | ---------: | -----: | ----------: |
| random per-symbol targets  |    1.00 |         1.00 |  1.02 |        0.78 |   1.03 |       1.01 |   1.08 |        1.25 |
| character classes          |    0.04 |         0.21 |  0.11 |        0.11 |   0.10 |       0.96 |   0.57 |        0.70 |
| classes and identity jumps |    0.04 |         0.12 |  0.12 |        0.10 |   0.10 |       0.97 |   0.81 |        0.95 |

The former 100–800× membership conversion penalty is gone. Union, concatenation and reversal exploit the 25× fewer
entries on character classes. Per-symbol workloads retain a small 24-byte-entry overhead. Native level operations are
faster across the board except for random single-level projection (1.18×):

| workload      | project_out | invert_levels | insert_level |
| ------------- | ----------: | ------------: | -----------: |
| random        |        1.18 |          0.76 |         0.94 |
| classes       |        0.08 |          0.06 |         0.06 |
| classes-jumps |        0.09 |          0.06 |         0.21 |

Composition remains up to 1.85× for jumped inputs on the 200-state workload, though the intersection of such operands
is smaller without widening. On a smaller no-jump case, intervals reduce entries by more than twofold and composition
takes 0.022× mata; the default dispatch stays with widening when compression does not pay off (1.06× there and for
jumped operands). Full/general composition is not accelerated yet. Raw measurements are in
`.tmp/nfaintv-native-ops/nft-summary.md`, `.tmp/nfaintv-native-ops/nft-levels-results.txt` and
`.tmp/nfaintv-native-ops/nft-compose-results.txt`.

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

### Jump semantics without `RepeatSymbol`

`RepeatSymbol` may later be removed, so that jumps only abbreviate levels and registers carry every copy. A jump
`q --[a,b]-> r` spanning `k` levels can then mean one of:

| meaning                                       | language of the jump        | in `mata::nft`              |
| --------------------------------------------- | --------------------------- | --------------------------- |
| repeat symbol (current)                       | `{(x, ..., x) : x ∈ [a,b]}` | `JumpMode::RepeatSymbol`    |
| independent choice per level                  | `[a,b]^k`                   | none                        |
| append don't-cares, as a skipped BDD variable | `[a,b] · Σ^(k-1)`           | `JumpMode::AppendDontCares` |

The last two coincide only when `[a,b]` is the whole alphabet. In both, a jump carries no data: it is an abbreviation of
a chain of `k` per-level edges labelled `[a,b], [a,b], ...` or `[a,b], Σ, ...`, and unwinding it costs `k` edges and
`k - 1` states, without any per-symbol expansion.

Consequences:

- Labels of different levels are independent, so `AlphabetPartition` refinement becomes sound for NFTs as for NFAs, and
  the native NFA product and antichain successor computation carry over. A jump meeting an explicit chain leaves the
  overlap on the first level and a shorter jump with the same label; the remainder does not depend on the symbol read,
  so no intermediate state has to remember a pending symbol, unlike the `RepeatSymbol` product and determinization.
- The append-don't-cares meaning keeps the widening fallback exact with existing code: widening `[a,b]` gives one jump
  per `x`, each meaning `x · Σ^(k-1)`, whose union is `[a,b] · Σ^(k-1)`. The wrappers already accept `jump_mode`. The
  independent-choice meaning has no `mata::nft` counterpart; its fallback has to unwind jumps into chains first.
- With the append-don't-cares meaning, an explicit `DONT_CARE` could become the interval `[0, max_ordinary]`. Whether
  composition relies on `DONT_CARE` behaving differently from that interval has not been checked.

Operation time is expected to drop against the current widening fallback, as for the native NFA products. This is an
expectation, not a measurement.

The cost is in identities. Without `RepeatSymbol` and without registers, `(x, x)` over `n` symbols cannot be one edge:
each `x` needs its own path, because a later level must know which symbol was read.

| encoding of an identity over `n` symbols and `k` levels |   edges |  extra states |
| ------------------------------------------------------- | ------: | ------------: |
| `NftIntv`, one `RepeatSymbol` jump                      |       1 |             0 |
| `mata::nft`, one jump per symbol                        |     `n` |             0 |
| independent jumps, no registers                         | `n · k` | `n · (k - 1)` |
| `Write(0)` followed by `SameAs(0)` on `[a,b]`           |     `k` |       `k - 1` |

Identities make up most of Noodler's `replace_all`, `toLower` and `toUpper` transducers. The 25× entry reduction of the
identity workload in the measurement above is expected to disappear without registers; how much of it is due to the
identity jumps has not been separated. Removing `RepeatSymbol` should therefore wait for the register labels.

### Operations on level-transition registers

The register is cleared at level 0, so its value can be encoded in the states between levels. This multiplies only the
intermediate states, by the number of possible values; level-0 states never carry a register. The relation stays
regular, and every existing NFT algorithm remains a correct fallback through this expansion. The values a slot may hold
form an intersection of label intervals, shifted by `Map`, which is again an interval, so the extra state is
"slot `k` ∈ `[lo, hi]`". Product states at level 0 stay `(p, q)`.

Cost per operation, from trivial to hard:

- **`apply`, membership, `post` on a concrete word** (trivial): keep the concrete value per configuration.
- **Union, concatenation, trim, reachability** (no change): trim may keep states reached only through unsatisfiable
  paths, which is still correct.
- **Emptiness, witnesses, shortest words, `get_words`** (moderate): no longer structural. `Write(0)` on `[a,b]` followed
  by `SameAs(0)` on `[c,d]` is empty unless the intervals overlap, while the `AutomatonBase` search would answer
  non-empty. The search state is a state together with the slot intervals.
- **Intersection** (moderate): intermediate product states carry slot aliases. `SameAs(i)` against `Write(j)` records
  `s_j = s_i`, with an offset under `Map`. One slot per operand needs one alias bit.
- **Composition, `project_out`** (moderate to hard, mostly existing logic): a projected level that wrote a slot leaves a
  pending value, and the next read of the slot becomes the write, with a narrowed domain. This is the pending-symbol
  tracking that `mata::nft` composition already does for `RepeatSymbol`.
- **`invert_levels`, `insert_levels`** (moderate): a reorder can move a read before its write, so labels are rewritten
  along paths.
- **Simulation reduction** (easy): compare `(interval, tag)` as an opaque label; sound, with less reduction.
- **Determinization, complement, inclusion, equivalence, minimization** (hard natively, easy through expansion): see
  below.

A deterministic automaton reading `y` after a `Write` must distinguish "`y` equals the slot" from "`y` is in the same
elementary interval but differs from the slot". The label language therefore needs a disequality guard, `NotSameAs(k)`,
or these operations expand. A native version is a second refinement next to `AlphabetPartition`: a label becomes an
elementary interval together with the earlier level it equals, or none. A two-level transition has 2 equality patterns
and a three-level one 5 (Bell numbers), which is finite and small. Singleton elementary intervals are the trap: in
`[a, a]`, "differs from the slot" is impossible once the slot holds `a`. This needs a per-symbol differential test like
the one for `NfaIntv`.

Proposed order: register labels with a check that every read has a writer earlier in the same level transition (a
data-flow pass over the levels); membership, `apply`, emptiness and witnesses; intersection; composition and
application, which Noodler uses; everything else through expansion until a native version pays off.

### Level-transition registers versus word registers

Registers that keep their value across the whole word subsume level-transition registers (write and read within one
level transition, overwrite in the next), but lose what makes these cheap:

- every state carries register information, not only intermediate ones; expansion multiplies the whole automaton by
  `n^r` for `r` registers, and product states at level 0 are no longer `(p, q)`;
- over unbounded alphabets, register automata (Kaminski and Francez, 1994) are not closed under complement, and their
  universality and inclusion are undecidable (Neven, Schwentick and Vianu, 2004). Over Mata's finite alphabet
  everything stays decidable, but only through the `n^r` expansion, and the native algorithms are new rather than
  adapted from the current ones;
- the known uses relate symbols at the same position, that is within one level transition: identity, `toLower` and
  `toUpper` as `x + c`, and the identity parts of `replace_all`. Relations between different positions, such as
  back-references, are handled by Noodler's word equations rather than by transducers. Noodler's sources have not been
  re-checked for other uses.

The level-transition scope is therefore kept as the defined semantics of the `Write`, `SameAs` and `Map` labels, not as
a separate mechanism. If a use for cross-position equality appears, the label format stays and only the clearing rule
and the algorithms change. Removing `RepeatSymbol` then costs an identity one edge per level instead of one jump: a
`k`-fold increase, independent of the alphabet size.

## String solving applications

`mata::applications::strings` builds the automata of string solving directly on the intervals.

`replace` builds reluctant replace transducers over an interval alphabet, as ranges from the smallest to the largest
Unicode code point. Single-symbol, literal and regex replaces build the composition of the marker and replacing
transducers directly instead of composing them. Identity on a range is one `RepeatSymbol` jump; the other branches
of a literal match are intersections of the alphabet with the elementary intervals the literal distinguishes. A
six-rule replace chain over 230 symbols builds in 46 µs where the per-symbol builder takes 9294 µs.

`seg_nfaintv` runs segmentation and noodlification of equations and transducers on the intervals. Products and
segmentation stay interval-based and noodles carry the levels of the product, so `RepeatSymbol` jumps of the
original transducer survive into its noodles instead of being unwound. When the interval form does not compress,
cost is dominated by per-segment simulation reduction rather than by the representation.

The consumers of these APIs are in z3-noodler on its `noodler-intervals` branch. Identity relations and
replace transducers are built in this form and composed, applied and noodlified without widening. Jumps are unwound
only where readings are transition-wise: Parikh images and model word extraction.

## Naming

**NFT transition** or **level transition** means the complete tuple across levels. **Per-level edge** means one edge in
the transition relation. **Intra-NFT-transition register** means the register scoped to that tuple. These terms are used
rather than "tuple-scoped register", which was less precise, or "transition-scoped register", which was ambiguous.
