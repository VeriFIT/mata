//! The `.mata` format.
//!
//! A text in the format is a list of sections, each with a type, keys with values, and body lines. A section is one
//! automaton in most cases.
//!
//! ```text
//! @NFA                  # the type
//! %Initial idle         # a key with the initial states
//! %Final idle           # a key with the final states
//! idle open busy        # a transition with its source, its symbol and its target
//! busy close idle
//! ```
//!
//! The type says what the section has.
//!
//! - `NFA` and `NFA-explicit` have names as symbols.
//! - `NFA-bits` has formulas over bits in place of symbols.
//! - `NFA-intervals` has letters and intervals of them, such as `[a-z]`, as [`read_label`] describes.
//! - `NFT`, `NFT-explicit` and `NFT-intervals` are the same for transducers.
//! - `TA-explicit` and `TT-explicit` are tree automata and tree transducers, which the crate `mata-tree` reads.
//! - `Regex` is for regular expressions. Nothing but this type is read of such a section.
//!
//! In an NFA, the letter `q` at the start of a state only marks a state, so `q1` and `1` are the same one. A key such
//! as `%States-enum` with a list of all states makes it a part of the name.
//!
//! A transition with a formula reads all vectors of bits that satisfy it.
//!
//! ```text
//! @NFA-bits
//! %Initial q0
//! %Final q1 q2
//! q0 a0 & !a1 q1        # all vectors with bit a0 set and bit a1 not set
//! q1 (a0 | a1) q2
//! ```
//!
//! The name of a bit starts with `a`. With the key `%Alphabet-auto`, it can be any name that does not start with `q` or
//! `n`. A list of transitions with plain symbols does not need this key. The crate `mata-core` turns the formulas into
//! plain symbols, in its module `mintermization`.
//!
//! The levels of a transducer are in two more keys. There are two levels without the second key, and a state that is
//! not listed has level 0.
//!
//! ```text
//! @NFT-explicit
//! %Initial q0
//! %Final q0
//! %Levels q0:0 q1:1
//! %LevelsNum 2
//! q0 a q1
//! q1 b q0
//! ```
//!
//! A key without a meaning for the section, such as `%Epsilon`, is ignored. A known key with a wrong ending, such as
//! `%Initial-x`, is an error.
//!
//! The automata of the crate `mata-core` have `Nfa::parse` and `write_mata` for a whole text, and most programs need
//! only these. The types here are for automata of other types, for the names of the states and for several automata in
//! one text. A text can be read in several ways.
//!
//! - [`Lines`] split it into tokens line by line, with no meaning given to them.
//! - [`Sections`] collect the tokens of each section.
//! - [`IntermediateAutomaton`] reads the names and formulas of a section that is an automaton. Its
//!   [`parse_all`](IntermediateAutomaton::parse_all) reads all automata in a text.
//! - [`ExplicitReader`] reads the most common automata, those with plain lists of transitions, straight into numbered
//!   states and symbols.
//!
//! The text is a string that the results borrow from. A stream is read into one first, by the standard library or
//! section by section with [`read_section`].

mod error;
mod explicit;
mod formula;
mod intermediate;
mod label;
mod lexer;
mod section;
mod state_names;

pub use error::ParseError;
pub use explicit::{ExplicitAutomaton, ExplicitReader};
pub use formula::{Formula, FormulaRef, Node, Operand, OperandKind, Operator, Root};
#[doc(hidden)]
pub use intermediate::TransitionBlock;
pub use intermediate::{
    AlphabetKind, AutomatonKind, FinalStates, IntermediateAutomaton, Transition,
};
pub use label::{LabelError, LabelProblem, read_label, write_label};
#[doc(hidden)]
pub use label::{read_tape_label, write_tape_label};
pub use lexer::{Line, Lines, NamedToken, Quotes, Token, quote_name, read_symbol, symbol_text};
#[doc(hidden)]
pub use lexer::{read_symbol_on_level, symbol_name, symbol_text_on_level};
#[doc(hidden)]
pub use section::SectionKey;
pub use section::{
    Keys, NamedLevels, Naming, NamingScheme, Namings, Section, Sections, read_section,
};
pub use state_names::{Named, NumberedAutomaton, StateNames};
