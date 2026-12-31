# The Mata file format for automata (.mata format) {#automata-format}

> [!WARNING]
> The Mata library currently supports only a subset of the whole format. Notably, the Mata library supports NFAs and NFTs (transducers), but not AFAs (their support is disabled). The Mata library may also not support all the additional features described in the format, such as special formulas, tracks, etc.

## Top-level file structure {#top-level-file-structure}

- The format is **line**-based. Lines can be connected by `\`.
- Lines are parsed into tokens. Tokens are delimited by white spaces, the format is **white space sensitive** with exception of formulas in transitions where expressions could be written without white spaces separating tokens.
- A file contains **sections** starting with a line of the form `@<SECTION-TYPE>`, containing an automaton or, in theory, anything. We will start with one section per file, containing an automaton, but it is obviously extensible to more sections and more kinds of things.
- In automata sections, non-empty lines are **key-value lines** of the form `%<KEY> [VALUE]`, **transition lines**,
  or **comment lines** starting with `#`. Several key-value lines with the same key mean that the key is mapped to the set of values, an occurrence without a value marks that the `KEY` is defined.
- Besides white spaces and the end of line, the following are **characters with special meaning**: `&`,`|`,`!`,`@`,`(`,`)`,`%`,`"`,`\`,`#` `[`,`]`,`a`,`q`,`n`,`t`,`f`.
  - `&`,`|`,`!`,`(`,`)` are logical operators used in Boolean formulas.
  - `[`,`]`,`-`,`^` enclose character classes, such as `[abcd-h]`, `[^abcd-h]`.
  - `@` opens the line with a section name and is used in transducer alphabet tokens of the form `x@a1`, `y@[10-55]`,...
  - `%` opens a key-value line.
  - `"` strings containing white spaces and special characters can be written in between `"`. The special characters lose their special meaning. The characters `"` and `\` inside a string must be escaped, i.e. `\"` and `\\`.
    A line break inside a string is written `\n`. A `\` before any other character is a part of the string.
  - `\` for escaping characters. `\` is also used to concatenate lines.
  - `a`,`q`,`n`,`t`,`f` are token type specifiers (alphabet, state, node, attribute, formula).
  - `#` starts a comment line.
- There are **words with a special meaning**: `\true`,`\false`, `\min`, `\max`. The first two represent true/false in Boolean formulas.
- The parser may recognise the special symbols as standalone tokens (does not apply to `q`,`a`,`n`,`t`,`f`,`#`) only if they appear in the special context where their special meaning applies, otherwise they should be treated as normal symbols.

We categorise automata according to their **transition type**, that is, the structure of their transitions, and by their **alphabet type**, i.e., how alphabet symbols on transitions are represented. It is expected that different parameters would be parsed into different data structures. These parameters should determine the name of the automata section.

## Alphabet type {#alphabet-type}

We categorise automata by the **alphabet type**, i.e., the representation of symbols on transitions. We will consider propositional formulae (over bit vectors), explicit symbols, intervals of numbers or unicode or ascii, or user-defined alphabet.

- **Explicit**: Just plain symbols. May be given implicitly or enumerated, or one can have some predefined alphabet, numbers, ascii, utf.
- **Bitvector**: Propositional variables, the syntax is the same as for explicit symbols.
- **Character class**: Character classes, i.e. sets of symbols as used in normal regular expressions, are of the form `[bla]` or `[^bla]` where `bla` is a sequence of symbols and intervals of symbols such as `a-z`, for instance `abcd-hij-z` denotes all lower case alphabet symbols. The `^` in front complements the entire class. The character `-` in sincluded as `\-`, analogously `\` and `^`. The special keywords `\min` and `\max` denote the first repsective the last letter the alphabet.

## Automata by their transition type {#automata-by-their-transition-type}

### NFA (Nondeterministic finite automata) {#nfa-nondeterministic-finite-automata}

- The transitions are triples consisting of a source state, transition formula, and target state. Note that a single explicit symbol or a single interval is also a transition formula.
- Both symbol literals and states are determined positionally. Markers or enumeration can also be used.
- Initial (final) states are defined by key-value line `%Initial"` (`%Final`) followed by an enumeration of states.

### AFA (Alternating finite automata) {#afa-alternating-finite-automata}

> [!WARNING]
> The Mata library currently does not support AFAs; their support is disabled.

- Transition lines are of the form `"<State> <Formula>"` representing the source state and the transition formula - a Boolean formula over symbol literals, states, and nodes.
- Several lines starting with the same state mean the disjunciton of the formulae. No line for the state means false.
- Initial (final) states are defined by key-value line `%Initial <Formula>"` (`"%Final <Formula>"`) where the Boolean formula is given over states.

The transition and alphabet type is encoded in the name of a section, e.g., `@NFA-explicit` denotes that a nondeterministic finite automaton over an explicit alphabet is given.

## Distinguishing between states, symbols, and nodes {#distinguishing-between-states-symbols-and-nodes}

- When the general formulas are used in transition (as in case of AFA), the type of a token cannot be determined by its position. We therefore require one of the three schemes for distinguishing token types:
  - By **enumeration**.
  - By **type-markers** (default). The literal is preceeded by a single character that specifies the type, we use `q` for states, `a` for symbols, and `n` for shared nodes. The marker _is_ a part of the thing's name.
  - **Automatic**. If all the other types are specified by enumeration or by markers, the third type may be marked as automatic, the parser will assign it to everything which is not of the two previous types.
- The typing scheme is specified as a key value line with the key `<Thing>-<Scheme>` where `<Thing>` may be `Alphabet`, `States`, or `Nodes`. `<Scheme>` may be `marked`, `enum`, or `auto`. The scheme `enum` is followed by an enumeration. For instance, we can have `%Alphabet-enum a b c karel`, `%Alphabet-auto`, `%Alphabet-marked`.
- Moreverover, in case of alphabet one can also use `utf-8`, `chars`, or `numbers` as typing scheme to denote that an alphabet is all utf-8 symbols, all characters, or all numbers respectively.
- Shared nodes are used to share same formula or part of formula among more transitions.

We support specifying **epsilons**, by a key-value line `%Epsilon <formula>` where formula has the same syntax and meaning as the formulae used in transitions (depends on the alphabet type and typing scheme). The formula may be just a single letter which is supposed to mean epsilon, it may be a disjunciton of letters, when we need several different epsilons, or a more complex formula describing boolean vectors that are supposed to mean epsilons. Use cases for multiple epsilons appear for instance in string solving.

## AFA and NFA Examples {#afa-and-nfa-examples}

```
@AFA-bits
%Initial q1
%Final !q1 & !q2
q1 q2 & (a1 | q1 | n1)
n1 q3 | q4
q1 a2 & q5
```

```
@AFA-explicit
%States-enum q r s t "(r,s)"
%Alphabet-auto
%Initial (q & r) | (s & t)
%Final !q & !r & !s & !t
q symbol | other_symbol & ("(r,s)" | r | s)
```

```
@AFA-intervals
%States-auto
%Alphabet-utf
%Initial (q & r) | ("(r,s)" & t)
%Final !q & !r
q [a-z] | [2-7] | [\u{1c}-\u{5c}] & ("(r,s)" | r | s)
```

```
@NFA-bits
%Alphabet-auto
%Initial q1 q2
%Final q3 q4
q1 (x &  y) | z q4
q2 x & !y q3
```

```
@NFA-intervals
%Alphabet-utf
%States-auto
%Initial q
%Final s
q [a-z] s
```

### NFA over intervals {#nfa-over-intervals}

`@NFA-intervals` sections are read as `mata::nfaintv::NfaIntv` by `nfaintv::builder::parse_from_mata()` and written by
`nfaintv::print_to_mata()`. `%Initial` is a list of states, and `%Final` is a list or a disjunction of states, a
conjunction of negated states such as `!q1 & !q2`, `\true`, or `\false`. The transitions are `source label target`; a
transition may also have labels `label | label | ...`. A label is a character class, a single letter, or `<eps>` for an
epsilon transition. A class contains a union of letters and inclusive ranges, such as `[ab0-9a-z]`, and `[^...]` is its
complement from `\min` to `\max`. A label of one interval is the transition, not all symbols of its class independently.

A letter is a UTF-8 character, its code point written `\u{hex}`, or `\min` and `\max` for symbols `0` and `0xfffffffe`.
Use `\c` to escape `-`, `]`, `^`, `[`, and `\`. The character `"` is written `\u{22}`. Quoted state names have their
usual meaning; a label containing characters that the tokenizer rejects or splits on must be quoted or written with the
`\u{...}` form. `%Alphabet-utf` and `%States-auto` are accepted as in the example above but are not interpreted by this
reader: states and labels are known by their positions.

## Transducer {#transducer}

> [!WARNING]
> The Mata library supports transducers only as NFTs in `@NFT-explicit` sections, where `%Levels q0:0 q1:1 ...`
> assigns the states to levels, each state to one, and `%LevelsNum` gives the number of levels. Tracks, as described
> below, are not supported.

A transducer has named tracks, and it has a key-value line starting with `%Tracks`. We use `<lit>@x` to say that the `<lit>` belongs to the track `x`. We may also specify their names by a type-identifier or enumeration. An example:

```
@AFA-intervals
%States-auto
%Tracks-auto
%Alphabet-utf
q [a-z]@x | [2-7]@y | [\u{1c}-\u{5c}]@z & ("(r,s)" | (r & s))
```

```
@AFA-intervals
%Tracks-auto
%Alphabet-bits
q a1@x | a2@z & ("(r,s)" | r | s)
```

## Special formulas and relations over symbols and transducer track names. {#special-formulas-and-relations-over-symbols-and-transducer-track-names}

It may be useful to specify relation between symbol variables or transducer tracks. These may be SMT formulas or something special, such as `a"x=y"` specifying that the two transducer tracks read the same symbol. We reserve the type letter `f` for this. We this fuzzy for now, to be concretized when it is actually needed.

```
@AFA-intervals
%Tracks-enum x y z
%Alphabet-enum a b c d e f h
q (a@x | b@z) & f"z=x" ("(r,s)" | (r & s))
```

The example above does not work in the current version where the special formulae and symbols are the same thing.

## Aliases {#aliases}

It could be good to allow a key-value line `%Alias bla bli`, which specifies an alias. The parser will replace occurrences of the token `bla` with the string `bli`.

## Attributes {#attributes}

We want to assign attributes to states, symbols, nodes, transducer tracks, transitions. The attributes are meant as something not relevant for the semantics of the automaton, for instance some attributes used when siplaying the automaton, such as colors.

1. An attribute inside a transition is a token such as a state, node, symbol. Its identifier is `t`. We can also give attributes to states, symbols, nodes by writing key-value lines of the form `%Attribute <state> <attribute>`.

## How the Mata library reads the format {#how-the-mata-library-reads-the-format}

The loaders of the Mata library (`mata::nfa::builder::parse_from_mata()`, `mata::nft::builder::parse_from_mata()`, the loaders of the Python bindings, and the readers of the Rust library) give each section to a fast reader when the section stays within the subset the reader covers, and to the general reader otherwise. Both read the same automaton, up to the numbering of states and of the minterms of bitvector alphabets. The general reader parses the section with `mata::parser::parse_mf()`. For NFAs, `mata::IntermediateAut` then parses the formulas of the section and `construct()` builds the automaton from it. For NFTs, `construct()` builds the transducer from the parsed section directly, where every name of a state is taken as it is.

- **Explicit reader** (`mata::nfa::builder::parse_explicit_from_mata()`, and its counterpart for NFTs): a single
  `@NFA` or `@NFA-explicit` section (`@NFT` or `@NFT-explicit` for NFTs) in which
  - the `%Initial` and `%Final` lines (and `%Levels` and `%LevelsNum` for NFTs) are plain lists of names,
  - every transition is a `source symbol target` triple of names,
  - the namings of states, symbols, and nodes are `auto` or `marked`,
  - and no unquoted name contains `&`, `|`, `!`, `(`, `)`, `%`, `@`, or `"`.
- **Bitvector reader** (`mata::nfa::builder::BitvectorNfaReader`): `@NFA-bits` sections, all of which given to one
  reader share one set of minterms. It reads directly the sections in which
  - every transition is `source formula target`, where the formula is a Boolean combination of unquoted symbol
    names, `\true`, and `\false` with `!`, `&`, `|`, and parentheses, not joined to the target by `&`,
  - `%Initial` is a plain list of states,
  - `%Final` is a plain list of states, a conjunction of negated states such as `!q1 & !q2`, `\true`, or `\false`,
  - and the namings are `auto` or `marked`.

  The other `@NFA-bits` sections, such as those with states in transition formulas, a disjunction in `%Initial`, or
  quoted names, are read by the general reader inside the bitvector reader, still over the shared minterms.

  Sections whose formulas or minterms need more than 2^24 nodes of binary decision diagrams are an error.

- **General reader**: everything else, such as other section types, Boolean formulas in explicit sections,
  enumerated namings (`%States-enum`, `%Alphabet-enum`), and malformed inputs, which it reports.

The readers of `@NFA` and `@NFT` sections know the keys `%Initial` and `%Final`, the keys `%Alphabet`, `%States`, and
`%Nodes`, alone or followed by `-` and one of the schemes `auto`, `enum`, `marked`, `chars`, and `utf`, and, in `@NFT`
sections only, `%Levels` and `%LevelsNum`. Keys are treated as follows:

- A known key has to be written exactly as above.
- A key that starts with a known one but has a wrong ending, such as `%Initial-x`, `%FinalStates`, or `%Alphabet-foo`,
  is an error. Such a key is most likely misspelled, and ignoring it would silently change the automaton.
- The readers do not support the schemes `utf-8`, `numbers`, and `bits` of `%Alphabet`. They are an error in an `@NFA`
  section and are ignored in an `@NFT` section.
- The states and symbols of an `@NFT` section are told apart by their position on the line, so its namings may leave
  out some of them.
- Any other key is ignored, such as `%Epsilon`, `%Attribute`, `%Alias`, and `%Tracks`, or `%Levels` in an `@NFA`
  section.
