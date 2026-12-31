//! Accepted and rejected words, walks over all accepted ones, their lengths, and words in UTF-8.

use std::pin::Pin;

use ffi::{
	FoundWord, IntervalBuffer, IntervalList, JumpMode, LengthList, LengthSet, StateList, Status,
	SymbolList, Word, insert_lengths,
};
use mata_core::nfa::{Epsilon, EqualLengthWords, WordOrder, Words, WordsOptions};
use mata_core::nft::{NftWords, WordsOfLengthsError};
use mata_core::{Automaton, IntervalNfa, Key, Nfa};
use mata_types::{IntervalSet, alphabet};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	accepts_only_empty_word as interval_accepts_only_empty_word,
	find_shortest_word as interval_find_shortest_word, find_word as interval_find_word,
	word_lengths as interval_word_lengths,
};
use crate::Nft;
use crate::bridge::{Items, assign_word, store_found, store_intervals};
use crate::intervals::invalid_symbols;
use crate::nft::max_size;
use crate::status::{Failure, report, try_report};

#[derive(Debug, Default)]
enum AcceptedWords {
	#[default]
	None,
	/// All words, or those up to some length.
	All(Words<'static>),
	/// Some words of one length.
	EqualLength(EqualLengthWords<'static>),
	/// Words of a transducer.
	Nft(NftWords<'static>),
}

impl AcceptedWords {
	fn start_all(&mut self, automaton: &'static Nfa, max_len: usize, is_sorted: bool) -> Status {
		report(|| {
			*self = AcceptedWords::All(automaton.words_with(WordsOptions {
				max_len,
				order: if is_sorted {
					WordOrder::Dictionary
				} else {
					WordOrder::ShortestFirst
				},
				epsilon: Epsilon::Symbol,
			}));
		})
	}

	fn start_shortest(&mut self, automaton: &'static Nfa) -> Status {
		report(|| {
			let words = automaton.shortest_words_with(Epsilon::Symbol);
			*self = AcceptedWords::EqualLength(words);
		})
	}

	fn start_shortest_from(
		&mut self,
		automaton: &'static Nfa,
		states: StateList,
		distances: StateList<'static>,
	) -> Status {
		report(|| {
			let words = automaton.shortest_words_from(&states, distances.distances());
			*self = AcceptedWords::EqualLength(words);
		})
	}

	fn start_longest(&mut self, automaton: &'static Nfa, is_bounded: &mut bool) -> Status {
		report(|| {
			let words = automaton.longest_words_with(Epsilon::Symbol);
			*is_bounded = words.is_some();
			*self = words.map_or(AcceptedWords::None, AcceptedWords::EqualLength);
		})
	}

	fn start_nft(
		&mut self,
		nft: &'static Nft,
		max_transitions: usize,
		mode: JumpMode,
		is_sorted: bool,
	) -> Status {
		try_report(|| {
			nft.levels().check_limit()?;

			let max_len = max_size(nft.levels().num_levels()).unwrap_or(usize::MAX);
			let nft = nft.read_as(mode.into());

			let words = if is_sorted {
				nft.sorted_words_up_to(max_transitions)
			} else {
				nft.words_up_to(max_transitions)
			};

			*self = AcceptedWords::Nft(words.max_len(max_len));

			Ok(())
		})
	}

	fn next(&mut self, word: Pin<&mut Word>, is_found: &mut bool) -> Status {
		try_report(|| {
			let next = match self {
				AcceptedWords::None => None,
				AcceptedWords::All(words) => words.next_word(),
				AcceptedWords::EqualLength(words) => words.next_word(),
				AcceptedWords::Nft(words) => words.next_word(),
			};

			*is_found = next.is_some();
			assign_word(word, Items::from(next.unwrap_or_default()));

			match self {
				AcceptedWords::Nft(words) if words.has_met_jump() => {
					Err(Failure::runtime("Nft::get_words: Unsupported jump mode."))
				}
				AcceptedWords::Nft(words) if !*is_found && words.has_longer() => Err(Failure::new(
					Status::LengthError,
					"Nft::get_words: a word has too many symbols",
				)),
				_ => Ok(()),
			}
		})
	}
}

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type FoundWord = crate::bridge::FoundWord;
		type IntervalBuffer = crate::bridge::IntervalBuffer;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		#[namespace = "mata::nft"]
		type JumpMode = crate::nft::ffi::JumpMode;
		type LengthList<'a> = crate::bridge::Items<'a, u32>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type Word = crate::bridge::Word;
	}

	unsafe extern "C++" {
		/// Lengths of words with the differences between one length and the next, which are 0 if there is only one length.
		type LengthSet;
		fn insert_lengths(lengths: Pin<&mut LengthSet>, least: usize, period: usize);
	}

	// If there is a symbol in `first_epsilon`, the words leave out the symbols from it on. The second function of each
	// pair does the same for an automaton over intervals, where a word has the first symbol of each interval.
	extern "Rust" {
		/// Stores some accepted word if there is any.
		fn find_word(
			automaton: &Automaton,
			first_epsilon: SymbolList,
			word: Pin<&mut FoundWord>,
		) -> Status;
		#[cxx_name = "find_word"]
		fn interval_find_word(
			automaton: &IntervalNfa,
			first_epsilon: SymbolList,
			word: Pin<&mut FoundWord>,
		) -> Status;

		/// Stores an accepted word that is as short as possible if there is any. The symbols that are left out do not count
		/// for its length.
		fn find_shortest_word(
			automaton: &Automaton,
			first_epsilon: SymbolList,
			word: Pin<&mut FoundWord>,
		) -> Status;
		#[cxx_name = "find_shortest_word"]
		fn interval_find_shortest_word(
			automaton: &IntervalNfa,
			first_epsilon: SymbolList,
			word: Pin<&mut FoundWord>,
		) -> Status;

		/// Stores some word over `symbols` that is not accepted if there is any. The symbols are sorted, but intervals can be
		/// in any order.
		fn find_rejected_word(
			automaton: &Automaton,
			symbols: SymbolList,
			word: Pin<&mut FoundWord>,
		) -> Status;
		#[cxx_name = "find_rejected_word"]
		fn interval_find_rejected_word(
			automaton: &IntervalNfa,
			symbols: IntervalList,
			word: Pin<&mut FoundWord>,
		) -> Status;
	}

	// The automaton or transducer of a walk neither moves nor changes until the walk ends.
	extern "Rust" {
		/// A walk over words that an automaton or a transducer accepts.
		type AcceptedWords;

		/// A walk over no words. The functions whose names begin with `start` make another one of it.
		fn no_words() -> Box<AcceptedWords>;

		/// Starts a walk over the accepted words of at most `max_len` symbols.
		///
		/// If `is_sorted` is set, the words come in the order of a dictionary, otherwise the shorter ones come first.
		fn start_all(
			self: &mut AcceptedWords,
			automaton: &'static Automaton,
			max_len: usize,
			is_sorted: bool,
		) -> Status;

		/// Starts a walk over the shortest accepted words, which come in the order of a dictionary.
		fn start_shortest(self: &mut AcceptedWords, automaton: &'static Automaton) -> Status;

		/// Starts a walk over the shortest words that lead from one of `states` to a final state.
		///
		/// `distances` has the length of a shortest word for each state of the automaton. States without an entry are
		/// left out.
		fn start_shortest_from(
			self: &mut AcceptedWords,
			automaton: &'static Automaton,
			states: StateList,
			distances: StateList<'static>,
		) -> Status;

		/// Starts a walk over the longest accepted words, which come in the order of a dictionary, or over none if there
		/// are words of any length. The last argument says which it is.
		fn start_longest(
			self: &mut AcceptedWords,
			automaton: &'static Automaton,
			is_bounded: &mut bool,
		) -> Status;

		/// Starts a walk over the words of the accepting runs with at most `max_transitions` transitions, in the same
		/// orders as `start_all`.
		fn start_nft(
			self: &mut AcceptedWords,
			nft: &'static Nft,
			max_transitions: usize,
			mode: JumpMode,
			is_sorted: bool,
		) -> Status;

		/// Stores the next word, and whether there is any.
		///
		/// The call fails once a walk over the words of a transducer comes to a jump in the mode `NoJump`, and at the end
		/// if a word was left out because it has too many symbols.
		fn next(self: &mut AcceptedWords, word: Pin<&mut Word>, is_found: &mut bool) -> Status;
	}

	// The second function of each pair does the same for an automaton over intervals.
	extern "Rust" {
		/// Stores whether the automaton accepts the empty word and no other one.
		fn accepts_only_empty_word(
			automaton: &Automaton,
			accepts_only_empty_word: &mut bool,
		) -> Status;
		#[cxx_name = "accepts_only_empty_word"]
		fn interval_accepts_only_empty_word(
			automaton: &IntervalNfa,
			accepts_only_empty_word: &mut bool,
		) -> Status;

		/// Adds the lengths of all accepted words.
		fn word_lengths(automaton: &Automaton, lengths: Pin<&mut LengthSet>) -> Status;
		#[cxx_name = "word_lengths"]
		fn interval_word_lengths(automaton: &IntervalNfa, lengths: Pin<&mut LengthSet>) -> Status;

		/// Stores the symbols that are accepted as a word, sorted.
		fn accepted_symbols(automaton: &Automaton, symbols: Pin<&mut Word>) -> Status;

		/// Stores the symbols that are accepted as a word, as sorted intervals.
		#[cxx_name = "accepted_symbols"]
		fn interval_accepted_symbols(
			automaton: &IntervalNfa,
			symbols: Pin<&mut IntervalBuffer>,
		) -> Status;

		/// Stores words that the transducer accepts together if there are any, one after the other. There is one for each
		/// level, and it has the length that `lengths` has for the level.
		///
		/// The call fails if there is not one length for each level, if the transducer has jumps or if the lengths are too
		/// large.
		fn nft_words_of_lengths(
			nft: &Nft,
			lengths: LengthList,
			words: Pin<&mut FoundWord>,
		) -> Status;
	}

	extern "Rust" {
		/// Stores the bytes of the UTF-8 encoding of the code points in `word`.
		fn encode_word(word: SymbolList, encoded: Pin<&mut Word>) -> Status;

		/// Stores the code points whose UTF-8 encoding is in `word`.
		fn decode_word(word: SymbolList, decoded: Pin<&mut Word>) -> Status;
	}
}

fn find_word<K: Key>(
	automaton: &Automaton<K>,
	first_epsilon: SymbolList,
	word: Pin<&mut FoundWord>,
) -> Status {
	report(|| {
		let epsilon = from_first(first_epsilon);
		store_found(word, automaton.find_accepted_word_with(epsilon));
	})
}

fn find_shortest_word<K: Key>(
	automaton: &Automaton<K>,
	first_epsilon: SymbolList,
	word: Pin<&mut FoundWord>,
) -> Status {
	report(|| {
		let epsilon = from_first(first_epsilon);
		store_found(word, automaton.find_shortest_word_with(epsilon));
	})
}

/// The symbols from the one in `first_epsilon` on stand for nothing, if there is one.
fn from_first(first_epsilon: SymbolList) -> Epsilon {
	first_epsilon
		.first()
		.map_or(Epsilon::Symbol, |&first| Epsilon::NothingFrom(first))
}

fn find_rejected_word(automaton: &Nfa, symbols: SymbolList, word: Pin<&mut FoundWord>) -> Status {
	report(|| {
		store_found(
			word,
			automaton.find_rejected_word_by_determinization(&symbols),
		);
	})
}

fn interval_find_rejected_word(
	automaton: &IntervalNfa,
	symbols: IntervalList,
	word: Pin<&mut FoundWord>,
) -> Status {
	try_report(|| {
		let symbols = symbols
			.intervals::<IntervalSet>()
			.map_err(invalid_symbols)?;

		store_found(
			word,
			automaton.find_rejected_word_by_determinization(&symbols),
		);

		Ok(())
	})
}

fn no_words() -> Box<AcceptedWords> {
	Box::default()
}

fn accepts_only_empty_word<K: Key>(
	automaton: &Automaton<K>,
	accepts_only_empty_word: &mut bool,
) -> Status {
	report(|| {
		*accepts_only_empty_word = automaton.accepts_only_empty_word_with(Epsilon::Symbol);
	})
}

fn word_lengths<K: Key>(automaton: &Automaton<K>, mut lengths: Pin<&mut LengthSet>) -> Status {
	report(|| {
		for length in automaton.word_lengths_with(Epsilon::Symbol) {
			insert_lengths(lengths.as_mut(), length.least, length.period);
		}
	})
}

fn accepted_symbols(automaton: &Nfa, symbols: Pin<&mut Word>) -> Status {
	report(|| {
		let accepted = automaton.accepted_symbols_with(Epsilon::Symbol);
		let accepted = accepted.into_iter().collect::<mata_types::Word>();
		assign_word(symbols, accepted.as_slice().into());
	})
}

fn interval_accepted_symbols(automaton: &IntervalNfa, symbols: Pin<&mut IntervalBuffer>) -> Status {
	report(|| {
		let accepted = automaton.accepted_symbols_with(Epsilon::Symbol);
		store_intervals(symbols, accepted.iter().copied());
	})
}

impl From<WordsOfLengthsError> for Failure {
	fn from(error: WordsOfLengthsError) -> Failure {
		Failure::invalid(format_args!("get_words_of_lengths(): {error}"))
	}
}

fn nft_words_of_lengths(nft: &Nft, lengths: LengthList, words: Pin<&mut FoundWord>) -> Status {
	try_report(|| {
		nft.levels().check_range()?;

		let lengths = lengths
			.iter()
			.map(|&length| length as usize)
			.collect::<Vec<_>>();

		let found = nft.find_words_of_lengths(&lengths)?;
		store_found(
			words,
			found.map(|words| words.into_iter().flatten().collect()),
		);

		Ok(())
	})
}

fn encode_word(word: SymbolList, encoded: Pin<&mut Word>) -> Status {
	try_report(|| {
		let bytes = alphabet::encode_utf8(&word)?;
		assign_word(encoded, bytes.as_slice().into());

		Ok(())
	})
}

fn decode_word(word: SymbolList, decoded: Pin<&mut Word>) -> Status {
	try_report(|| {
		let code_points = alphabet::decode_utf8(&word)?;
		assign_word(decoded, code_points.as_slice().into());

		Ok(())
	})
}
