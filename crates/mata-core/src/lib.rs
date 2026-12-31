//! Finite automata and transducers, with the operations that verification and string solving need. This is the library
//! Mata in Rust.
//!
//! A program opens files, reads them and closes them. Does it do so in the right order in every run?
//!
//! ```
//! use mata_core::Nfa;
//!
//! // The letters o, r and c stand for the three steps. A file may be read many times before it is closed.
//! let allowed = Nfa {
//!     delta: [(0, b'o', 1), (1, b'r', 1), (1, b'c', 0)].into(),
//!     initial: [0].into(),
//!     finals: [0].into(),
//! };
//!
//! // The program can open the next file without closing the last one.
//! let program = Nfa {
//!     delta: [(0, b'o', 1), (1, b'r', 2), (2, b'c', 0), (2, b'o', 1)].into(),
//!     initial: [0].into(),
//!     finals: [0].into(),
//! };
//!
//! assert!(!program.is_included_in(&allowed));
//!
//! // A run in the wrong order, here ororc.
//! let run = program.find_word_not_in(&allowed).expect("there is one");
//! assert!(program.accepts(&run));
//! assert!(!allowed.accepts(&run));
//!
//! // The automaton for all of them.
//! let wrong = &program - &allowed;
//! assert!(wrong.accepts(b"ororc"));
//! assert!(!wrong.accepts(b"orcorc"));
//! ```
//!
//! # Modules
//!
//! The types that all modules share are at the root of the crate, such as [`State`], [`Symbol`], [`Interval`] and
//! [`Limits`].
//!
//! Symbols and text:
//! - [`alphabet`] gives names to symbols.
//! - [`mintermization`] makes symbols for transitions that have formulas over bits, such as `a & !b`.
//! - [`bdd`] has the binary decision diagrams for these formulas.
//! - [`parser`] reads the `.mata` format.
//!
//! Automata over words:
//! - [`nfa`] has the automata, [`Nfa`] over symbols and [`IntervalNfa`] over intervals of symbols.
//! - [`nft`] has the transducers, [`Nft`] and [`IntervalNft`], which read several words at once.
//! - [`delta`] has the transitions of both.
//! - [`simulation`] compares the states of any labelled transition system.
//!
//! The modules [`alphabet`], [`simulation`] and [`parser`] come from the crates `mata-types`, `mata-simulation` and
//! `mata-syntax`, which can also serve another automata library. Other crates build on this one:
//! - `mata-regex` turns a regular expression into an automaton and back.
//! - `mata-strings` has noodles, which split string equations, and transducers that replace.
//! - `mata-sat-minimization` finds the smallest automaton for a language with a SAT or QBF solver.
//! - `mata-tree` has tree automata and tree transducers.
//!
//! # States, symbols and words
//!
//! - The states of an automaton are numbered from 0. A [`State`] is only its number and does not know its automaton.
//! - A [`Symbol`] is a number too. An automaton from a regular expression reads bytes, so its letter `a` is the
//!   symbol 97. An automaton from a text has the symbols that an [`alphabet`] gives to its names. Automata that are
//!   compared or combined need the same alphabet, as [`parse`](Nfa::parse) shows.
//! - An automaton can also read vectors of bits, with a formula on each transition. By [`mintermization`], it becomes
//!   one over symbols, on which all operations work.
//! - A transition under [`EPSILON`](Symbol::EPSILON) reads nothing. The options of an operation can change this, see
//!   [`Epsilon`](nfa::Epsilon).
//! - A transition of a transducer under [`DONT_CARE`](Symbol::DONT_CARE) reads any one symbol. For other automata, this
//!   is a symbol like the others.
//! - An automaton does not know its alphabet. An operation that needs one, such as
//!   [`complement`](Automaton::complement), takes the symbols as an argument.
//! - A [`Word`] is a vector of symbols. Many functions also take `b"ab"` or `"ab".chars()`.
//! - Every state of a transducer has a [`Level`], the number of the tape that is read next. The page of
//!   [`Transducer`] explains them.
//!
//! Small automata can be written down as they are.
//!
//! ```
//! use mata_core::Nfa;
//!
//! // The words over a and b that end with b.
//! let nfa = Nfa {
//!     delta: [(0, b'a', 0), (0, b'b', 0), (0, b'b', 1)].into(),
//!     initial: [0].into(),
//!     finals: [1].into(),
//! };
//!
//! assert!(nfa.accepts(b"aab"));
//! assert_eq!(nfa.determinize().num_states(), 2);
//! ```
//!
//! # Forms of an operation
//!
//! Many operations have more than one form, which the ending of the name tells apart.
//!
//! - [`determinize`](Automaton::determinize) does what most users want.
//! - [`determinize_with`](Automaton::determinize_with) takes options. The other forms use their defaults.
//! - [`determinize_within`](Automaton::determinize_within) takes [`Limits`] and gives up when the result gets larger.
//! - [`determinize_while`](Automaton::determinize_while) calls a function for each new state, which can stop it.
//! - [`into_complement`](Automaton::into_complement) takes the automaton itself and can reuse its memory.
//!
//! The results of determinization, complements, differences, products and compositions can be much larger than their
//! operands, and can fill the memory. Use the forms with limits for inputs that you do not trust.
//!
//! # Errors and panics
//!
//! - An operation returns an error if its input can be wrong, such as a text with a mistake or levels that two
//!   transducers do not share.
//! - It returns `None` if there is nothing to return, such as a word of an automaton that accepts none.
//! - It panics only as its docs say under "Panics". Most often, this is for a result with more states than
//!   [`MAX_STATES`](State::MAX_STATES). The forms with limits return an error before that.
//!
//! # Results
//!
//! A result has the right language, or relates the right words. The numbers of its states can change with the next
//! version, but not from one run to the next. The details are under [numbers of states](nfa#numbers-of-states), and
//! [comparison](nfa#comparison) tells how to compare two automata.
//!
//! # Limits
//!
//! - An automaton has fewer than 2^32 states, see [`MAX_STATES`](State::MAX_STATES), or any number that fits into the
//!   memory with the feature `state64`. The operations that number the transitions have the limit
//!   [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS).
//! - Inclusion, equivalence and universality take exponential time in the worst case, and no [`Limits`] stop them.
//! - For transducers with transitions under `EPSILON`, [`is_included_in`](Nft::is_included_in) can return `false`
//!   although the other one accepts all the words. It never returns `true` wrongly.
//! - An interval becomes one transition for each symbol in [`to_nfa`](Automaton::to_nfa) and
//!   [`to_nft`](Transducer::to_nft). An [`AlphabetPartition`](nfa::AlphabetPartition) or an
//!   [`NftPartition`](nft::NftPartition) has one symbol for all that the transitions do not tell apart.
//! - The readers of formulas over bits have a limit on the nodes of diagrams, as a [`BddManager`](bdd::BddManager) has.
//!   They have none on the transitions that come out of the formulas, and a short text can stand for very many.
//!
//! # Features
//!
//! - `serde` serializes an [`Automaton`], a [`Transition`] and the types in it, and an [`Alphabet`].
//! - `state64` numbers states with 64 bits instead of 32. Automata then take more memory. It needs a target with 64
//!   bits.
//!
//! # Threads
//!
//! Many threads can read one automaton at the same time. No operation starts threads of its own.

#![forbid(unsafe_code)]

pub mod bdd;
pub mod delta;
pub mod mintermization;
pub mod nfa;
pub mod nft;

pub(crate) use delta::KeyGroups;
#[doc(inline)]
pub use delta::{Delta, Key, Transition};
pub use mata_simulation as simulation;
pub use mata_syntax::parser;
pub use mata_types::alphabet;
#[doc(inline)]
pub use mata_types::{
    Alphabet, AlphabetError, Interval, IntervalError, IntervalSet, Level, LevelError, Levels,
    LimitExceeded, Limits, Renaming, RenamingIter, Run, SparseSet, State, StateSet, StateSetIter,
    Symbol, TooManyStates, Word,
};
#[doc(inline)]
pub use nfa::{Automaton, IntervalNfa, Nfa, Product};
#[doc(inline)]
pub use nft::{IntervalNft, Nft, Transducer};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
