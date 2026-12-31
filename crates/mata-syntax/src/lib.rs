//! The `.mata` format of the automata library Mata, for automata of any type.
//!
//! An automaton is a list of transitions, each from one state to another one under a symbol, and some of its states are
//! initial and some are final. A text in the format has names for the states and symbols. The readers of this crate
//! give them numbers, and a program puts these into its own type.
//!
//! ```
//! use mata_types::{Alphabet, State, Symbol};
//! use mata_syntax::parser::{AutomatonKind, ExplicitReader, ParseError};
//!
//! /// The transitions from each state, and where a word can start and end.
//! struct Machine {
//!     next: Vec<Vec<(Symbol, State)>>,
//!     start: Vec<State>,
//!     end: Vec<State>,
//! }
//!
//! /// Reads the text of a file. `None` if it needs one of the slower readers.
//! fn read(text: &str, alphabet: &mut Alphabet) -> Result<Option<Machine>, ParseError> {
//!     let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, alphabet);
//!     let transitions = reader.by_ref().collect::<Vec<_>>();
//!
//!     Ok(reader.finish()?.map(|automaton| {
//!         let mut next = vec![Vec::new(); automaton.names.num_states()];
//!         for (source, symbol, target) in transitions {
//!             next[source].push((symbol, target));
//!         }
//!
//!         Machine { next, start: automaton.initial, end: automaton.finals }
//!     }))
//! }
//!
//! let text = "@NFA\n%Initial q0\n%Final q0\nq0 open q1\nq1 close q0\n";
//! let mut alphabet = Alphabet::new();
//! let machine = read(text, &mut alphabet)?.expect("the text is a plain list of transitions");
//!
//! let [open, close] = [0, 1].map(Symbol::new);
//! assert_eq!(alphabet.name(close), Some("close"));
//! assert_eq!(machine.next[0], [(open, State::from(1))]);
//! assert_eq!(machine.start, machine.end);
//! # Ok::<(), ParseError>(())
//! ```
//!
//! The same type is written line by line. The function [`symbol_text`](parser::symbol_text) puts a name into quotes if
//! the format needs them. An [`IntermediateAutomaton`](parser::IntermediateAutomaton) has the names of a text, without
//! any numbers, and reads everything that the format allows.
//!
//! ```
//! # use mata_types::{Alphabet, State, Symbol};
//! # struct Machine {
//! #     next: Vec<Vec<(Symbol, State)>>,
//! #     start: Vec<State>,
//! #     end: Vec<State>,
//! # }
//! use std::error::Error;
//! use std::fmt::Write;
//!
//! use mata_syntax::parser::{IntermediateAutomaton, Quotes, symbol_text};
//!
//! fn write(machine: &Machine, alphabet: &Alphabet) -> Result<String, Box<dyn Error>> {
//!     let mut text = "@NFA\n".to_owned();
//!
//!     for (key, states) in [("Initial", &machine.start), ("Final", &machine.end)] {
//!         let names = states.iter().map(|state| format!(" {state}"));
//!         writeln!(text, "%{key}{}", names.collect::<String>())?;
//!     }
//!
//!     for (source, transitions) in machine.next.iter().enumerate() {
//!         for &(symbol, target) in transitions {
//!             writeln!(text, "q{source} {} {target}", symbol_text(symbol, alphabet)?)?;
//!         }
//!     }
//!
//!     Ok(text)
//! }
//!
//! let alphabet = Alphabet::from_names(["open", "shut it"])?;
//! let [open, shut] = [0, 1].map(Symbol::new);
//! let [p, q] = [0, 1].map(State::from);
//! let next = vec![vec![(open, q)], vec![(shut, p)]];
//! let machine = Machine { next, start: vec![p], end: vec![p] };
//!
//! let text = write(&machine, &alphabet)?;
//! assert!(text.ends_with("q0 open q1\nq1 \"shut it\" q0\n"));
//!
//! let automata = IntermediateAutomaton::parse_all(&text, Quotes::Drop)?;
//! let transition = &automata[0].transitions[1];
//! assert_eq!(transition.source.token(), "q1");
//! assert_eq!(transition.formula.to_string(), "shut it & q0");
//! # Ok::<(), Box<dyn Error>>(())
//! ```
//!
//! # Modules
//!
//! - [`parser`] reads and writes the format, and describes it.
//!
//! The crate `mata-core` has automata with their operations, and reads and writes them with this crate.
//!
//! # Errors and limits
//!
//! - A reader returns a [`ParseError`](parser::ParseError) if a text is malformed. A text never makes it panic.
//! - The text is in the memory as a whole. The function [`read_section`](parser::read_section) takes one section after
//!   the other from a stream.
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

pub mod parser;
