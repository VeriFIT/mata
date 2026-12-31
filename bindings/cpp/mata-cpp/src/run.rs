//! Steps over symbols and words, for automata and for transducers, which read a word on each tape.

use std::cell::RefCell;
use std::pin::Pin;

use ffi::{
	FoundWord, JumpMode, PostGoal, PostOptions, StateBuffer, StateList, Status, SymbolList,
	TapeWordList, Word, WordList,
};
use mata_core::nfa::{Epsilon, Frontier};
use mata_core::nft::{EpsilonClosure, TapeWords};
use mata_core::{Automaton, Key, Transducer};
use mata_types::{Level, Symbol};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	accepts as interval_accepts, epsilon_closure as interval_epsilon_closure,
	nft_accepts as interval_nft_accepts, nft_post as interval_nft_post,
	nft_post_until as interval_nft_post_until, nft_split_word as interval_nft_split_word,
	nft_successors as interval_nft_successors, nft_word_for_path as interval_nft_word_for_path,
	post as interval_post, read_word as interval_read_word,
	read_word_deterministic as interval_read_word_deterministic,
	shortest_accepting_run as interval_shortest_accepting_run,
	word_for_path as interval_word_for_path,
};
use crate::bridge::{
	Items, Shared, assign_states, assign_word, store_found, store_if_found, store_states,
};
use crate::nft::limits;
use crate::status::{Failure, report, try_report};
use crate::{Nft, State};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// The word of one tape of a transducer.
	#[derive(Clone, Copy, Debug)]
	struct TapeWord<'a> {
		/// The level of the tape.
		level: u32,
		/// The word.
		word: SymbolList<'a>,
	}

	/// How a transducer reads the words of some tapes. From a tape without a word, it may read anything.
	#[derive(Clone, Copy, Debug)]
	struct PostOptions {
		/// How jumps are read.
		mode: JumpMode,
		/// Whether it may read nothing from the words in whole rounds before them.
		closes_before: bool,
		/// The same after them.
		closes_after: bool,
	}

	extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type FoundWord = crate::bridge::FoundWord;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		#[namespace = "mata::nft"]
		type JumpMode = crate::nft::ffi::JumpMode;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type State = crate::bridge::Shared<crate::State>;
		type StateBuffer = crate::bridge::StateBuffer;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type TapeWordList<'a> = crate::bridge::Items<'a, TapeWord<'a>>;
		type Word = crate::bridge::Word;
		type WordList<'a> = crate::bridge::Items<'a, crate::bridge::Items<'a, mata_types::Symbol>>;
	}

	unsafe extern "C++" {
		/// The condition for a state to end a search, which also gets the number of symbols read from each word in the
		/// order of the levels.
		type PostGoal;
		/// Whether there is a condition.
		fn is_set(self: &PostGoal) -> bool;
		fn call(self: &PostGoal, state: State, positions: SizeList) -> bool;
	}

	// The second function of each pair does the same for an automaton over intervals. A word that it stores has the first
	// symbol of each interval.
	//
	// Transitions under `EPSILON` read nothing if `skips_epsilon` is set, and that symbol otherwise.
	extern "Rust" {
		/// Stores the states that transitions under `symbol` from the given states lead to, sorted.
		///
		/// If `closes_before` or `closes_after` is set, transitions under `EPSILON` are followed before or after the step. A
		/// step under `EPSILON` itself is then such a closure.
		fn post(
			automaton: &Automaton,
			states: StateList,
			symbol: u32,
			closes_before: bool,
			closes_after: bool,
			targets: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "post"]
		fn interval_post(
			automaton: &IntervalNfa,
			states: StateList,
			symbol: u32,
			closes_before: bool,
			closes_after: bool,
			targets: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the given states and all that transitions under `epsilons` lead to from them, sorted.
		fn epsilon_closure(
			automaton: &Automaton,
			states: StateList,
			epsilons: SymbolList,
			closure: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "epsilon_closure"]
		fn interval_epsilon_closure(
			automaton: &IntervalNfa,
			states: StateList,
			epsilons: SymbolList,
			closure: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores whether the automaton accepts the word, or a prefix of it if `is_prefix_enough` is set.
		fn accepts(
			automaton: &Automaton,
			word: SymbolList,
			skips_epsilon: bool,
			is_prefix_enough: bool,
			is_accepted: &mut bool,
		) -> Status;
		#[cxx_name = "accepts"]
		fn interval_accepts(
			automaton: &IntervalNfa,
			word: SymbolList,
			skips_epsilon: bool,
			is_prefix_enough: bool,
			is_accepted: &mut bool,
		) -> Status;

		/// Stores the states in which the automaton can be after reading the word, sorted.
		fn read_word(
			automaton: &Automaton,
			word: SymbolList,
			skips_epsilon: bool,
			states: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "read_word"]
		fn interval_read_word(
			automaton: &IntervalNfa,
			word: SymbolList,
			skips_epsilon: bool,
			states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the state in which a deterministic automaton is after reading the word, and whether there is one.
		fn read_word_deterministic(
			automaton: &Automaton,
			word: SymbolList,
			state: &mut State,
			is_found: &mut bool,
		) -> Status;
		#[cxx_name = "read_word_deterministic"]
		fn interval_read_word_deterministic(
			automaton: &IntervalNfa,
			word: SymbolList,
			state: &mut State,
			is_found: &mut bool,
		) -> Status;

		/// Stores the word that a run along the path reads if there is such a run.
		fn word_for_path(
			automaton: &Automaton,
			path: StateList,
			word: Pin<&mut FoundWord>,
		) -> Status;
		#[cxx_name = "word_for_path"]
		fn interval_word_for_path(
			automaton: &IntervalNfa,
			path: StateList,
			word: Pin<&mut FoundWord>,
		) -> Status;

		/// Stores the word and the states of a shortest accepting run from `state`.
		///
		/// `distances` holds for every state the length of the shortest path to a final state, or the largest number if there
		/// is none.
		fn shortest_accepting_run(
			automaton: &Automaton,
			state: State,
			distances: StateList,
			word: Pin<&mut Word>,
			path: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "shortest_accepting_run"]
		fn interval_shortest_accepting_run(
			automaton: &IntervalNfa,
			state: State,
			distances: StateList,
			word: Pin<&mut Word>,
			path: Pin<&mut StateBuffer>,
		) -> Status;
	}

	// The second function of each pair does the same for a transducer over intervals.
	extern "Rust" {
		/// Stores the states that the transitions of the given states that can read `symbol` lead to, sorted, whatever the
		/// levels are.
		fn nft_successors(
			nft: &Nft,
			states: StateList,
			symbol: u32,
			targets: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "nft_successors"]
		fn interval_nft_successors(
			nft: &IntervalNft,
			states: StateList,
			symbol: u32,
			targets: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores the states on level 0 in which the transducer can be after it started in one of the given states and
		/// read the words, sorted.
		fn nft_post(
			nft: &Nft,
			states: StateList,
			words: TapeWordList,
			options: PostOptions,
			ends: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "nft_post"]
		fn interval_nft_post(
			nft: &IntervalNft,
			states: StateList,
			words: TapeWordList,
			options: PostOptions,
			ends: Pin<&mut StateBuffer>,
		) -> Status;

		/// Does the same as `nft_post` until the goal is met, if there is one, and also stores the states after any
		/// prefixes of the words in `passed`.
		fn nft_post_until(
			nft: &Nft,
			states: StateList,
			words: TapeWordList,
			options: PostOptions,
			goal: &PostGoal,
			ends: Pin<&mut StateBuffer>,
			passed: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "nft_post_until"]
		fn interval_nft_post_until(
			nft: &IntervalNft,
			states: StateList,
			words: TapeWordList,
			options: PostOptions,
			goal: &PostGoal,
			ends: Pin<&mut StateBuffer>,
			passed: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores whether the transducer accepts the words, or some prefixes of them if `is_prefix_enough` is set.
		fn nft_accepts(
			nft: &Nft,
			words: TapeWordList,
			mode: JumpMode,
			is_prefix_enough: bool,
			is_accepted: &mut bool,
		) -> Status;
		#[cxx_name = "nft_accepts"]
		fn interval_nft_accepts(
			nft: &IntervalNft,
			words: TapeWordList,
			mode: JumpMode,
			is_prefix_enough: bool,
			is_accepted: &mut bool,
		) -> Status;

		/// Stores the word that a run along the path reads from all tapes in turns if there is such a run. An interval is
		/// read as its first symbol.
		fn nft_word_for_path(nft: &Nft, path: StateList, word: Pin<&mut FoundWord>) -> Status;
		#[cxx_name = "nft_word_for_path"]
		fn interval_nft_word_for_path(
			nft: &IntervalNft,
			path: StateList,
			word: Pin<&mut FoundWord>,
		) -> Status;

		/// Stores the words of all tapes, one after the other and all of the same length, for a word that has one symbol
		/// of every tape after the other in each round.
		///
		/// The call fails if the last round is not complete.
		fn nft_split_word(nft: &Nft, word: SymbolList, words: Pin<&mut Word>) -> Status;
		#[cxx_name = "nft_split_word"]
		fn interval_nft_split_word(
			nft: &IntervalNft,
			word: SymbolList,
			words: Pin<&mut Word>,
		) -> Status;

		/// Stores the word that has one symbol of every tape after the other in each round, where the words that are
		/// shorter than others go on with `EPSILON`.
		///
		/// The call fails unless there is one word for each tape.
		fn nft_join_words(nft: &Nft, words: WordList, word: Pin<&mut Word>) -> Status;
	}
}

thread_local! {
	/// It keeps its memory for the next call.
	static FRONTIER: RefCell<Frontier> = RefCell::default();
}

fn post<K: Key>(
	automaton: &Automaton<K>,
	states: StateList,
	symbol: u32,
	closes_before: bool,
	closes_after: bool,
	targets: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let symbol = Symbol::new(symbol);
		let is_closure = symbol.is_epsilon() && (closes_before || closes_after);

		FRONTIER.with_borrow_mut(|frontier| {
			frontier.start_at(&states);

			if closes_before || is_closure {
				frontier.close(automaton, [Symbol::EPSILON]);
			}

			if !is_closure {
				frontier.step(automaton, symbol);

				if closes_after {
					frontier.close(automaton, [Symbol::EPSILON]);
				}
			}

			assign_states(targets, Items::from(&**frontier));
		});
	})
}

fn epsilon_closure<K: Key>(
	automaton: &Automaton<K>,
	states: StateList,
	epsilons: SymbolList,
	closure: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		FRONTIER.with_borrow_mut(|frontier| {
			frontier.start_at(&states);
			frontier.close(automaton, &epsilons);
			assign_states(closure, Items::from(&**frontier));
		});
	})
}

fn meaning(skips_epsilon: bool) -> Epsilon {
	if skips_epsilon {
		Epsilon::Nothing
	} else {
		Epsilon::Symbol
	}
}

fn accepts<K: Key>(
	automaton: &Automaton<K>,
	word: SymbolList,
	skips_epsilon: bool,
	is_prefix_enough: bool,
	is_accepted: &mut bool,
) -> Status {
	report(|| {
		let epsilon = meaning(skips_epsilon);

		*is_accepted = if is_prefix_enough {
			automaton.accepts_prefix_with(word.items(), epsilon)
		} else {
			automaton.accepts_with(word.items(), epsilon)
		};
	})
}

fn read_word<K: Key>(
	automaton: &Automaton<K>,
	word: SymbolList,
	skips_epsilon: bool,
	states: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let reached = automaton.read_word_with(word.items(), meaning(skips_epsilon));
		store_states(states, &reached);
	})
}

fn read_word_deterministic<K: Key>(
	automaton: &Automaton<K>,
	word: SymbolList,
	state: &mut State,
	is_found: &mut bool,
) -> Status {
	report(|| {
		let last = automaton.read_word_deterministic(&word);
		store_if_found(last, state, is_found);
	})
}

fn word_for_path<K: Key>(
	automaton: &Automaton<K>,
	path: StateList,
	word: Pin<&mut FoundWord>,
) -> Status {
	report(|| store_found(word, automaton.word_for_path(&path)))
}

fn shortest_accepting_run<K: Key>(
	automaton: &Automaton<K>,
	state: ffi::State,
	distances: StateList,
	word: Pin<&mut Word>,
	path: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		let run = automaton
			.find_shortest_run_from(*state, distances.distances())
			.ok_or_else(|| {
				Failure::invalid(format_args!(
					"no final state can be reached from state {}",
					*state
				))
			})?;

		assign_word(word, run.word.as_slice().into());
		assign_states(path, run.path.as_slice().into());

		Ok(())
	})
}

impl PostOptions {
	fn apply<'a>(self, words: &TapeWordList<'a>) -> TapeWords<'a> {
		let closure = match (self.closes_before, self.closes_after) {
			(false, false) => EpsilonClosure::None,
			(true, false) => EpsilonClosure::Before,
			(false, true) => EpsilonClosure::After,
			(true, true) => EpsilonClosure::BeforeAndAfter,
		};

		tape_words(words).closure(closure)
	}
}

fn tape_words<'a>(words: &TapeWordList<'a>) -> TapeWords<'a> {
	words
		.items()
		.iter()
		.map(|tape| (Level::new(tape.level), tape.word.items()))
		.collect()
}

fn nft_successors<K: Key>(
	nft: &Transducer<K>,
	states: StateList,
	symbol: u32,
	targets: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		FRONTIER.with_borrow_mut(|frontier| {
			frontier.start_at(&states);
			frontier.read_symbol(nft, symbol.into());
			assign_states(targets, Items::from(&**frontier));
		});
	})
}

fn nft_post<K: Key>(
	nft: &Transducer<K>,
	states: StateList,
	words: TapeWordList,
	options: PostOptions,
	ends: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		FRONTIER.with_borrow_mut(|frontier| {
			frontier.start_at(&states);
			let nft = nft.read_as(options.mode.into());
			nft.read_words(frontier, &options.apply(&words));
			assign_states(ends, Items::from(&**frontier));
		});
	})
}

fn nft_post_until<K: Key>(
	nft: &Transducer<K>,
	states: StateList,
	words: TapeWordList,
	options: PostOptions,
	goal: &PostGoal,
	ends: Pin<&mut StateBuffer>,
	passed: Pin<&mut StateBuffer>,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let has_goal = goal.is_set();
		let nft = nft.read_as(options.mode.into());

		let reached =
			nft.read_words_until(states.iter(), &options.apply(&words), |state, positions| {
				has_goal && goal.call(Shared(state), positions.into())
			});

		store_states(ends, &reached.ends);
		store_states(passed, &reached.passed);

		Ok(())
	})
}

fn nft_accepts<K: Key>(
	nft: &Transducer<K>,
	words: TapeWordList,
	mode: JumpMode,
	is_prefix_enough: bool,
	is_accepted: &mut bool,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let words = tape_words(&words);
		let nft = nft.read_as(mode.into());

		*is_accepted = if is_prefix_enough {
			nft.accepts(&words.any_prefixes())
		} else {
			nft.accepts(&words)
		};

		Ok(())
	})
}

fn nft_word_for_path<K: Key>(
	nft: &Transducer<K>,
	path: StateList,
	word: Pin<&mut FoundWord>,
) -> Status {
	try_report(|| {
		let limits = limits(nft.levels().num_levels());
		store_found(word, nft.word_for_path_within(&path, &limits)?);

		Ok(())
	})
}

fn nft_split_word<K: Key>(nft: &Transducer<K>, word: SymbolList, words: Pin<&mut Word>) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let limits = limits(nft.levels().num_levels());
		let split = nft.split_word_within(&word, &limits)?.ok_or_else(|| {
			Failure::invalid(format_args!(
				"mk_level_word_from_word: received a word whose length does not correspond to the number of levels \
				 (not a multiple of number of levels); word length: {}, number of levels: {}",
				word.len(),
				nft.levels().num_levels()
			))
		})?;

		assign_word(words, split.concat().as_slice().into());

		Ok(())
	})
}

fn nft_join_words(nft: &Nft, words: WordList, word: Pin<&mut Word>) -> Status {
	try_report(|| {
		let words = words.iter().map(Items::items).collect::<Vec<_>>();

		let limits = limits(nft.levels().num_levels());
		let joined = nft.join_words_within(words.iter().copied(), &limits)?.ok_or_else(|| {
			Failure::invalid(format_args!(
				"mk_word_from_level_word: received level_words whose number of levels does not correspond to the \
				 number of levels in the NFT; number of levels in level_words: {}, number of levels in the NFT: {}",
				words.len(),
				nft.levels().num_levels()
			))
		})?;

		assign_word(word, Items::from(&*joined));

		Ok(())
	})
}
