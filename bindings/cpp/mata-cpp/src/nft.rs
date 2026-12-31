//! Transducers over symbols or intervals, from their making to edits of their transitions and levels.

use std::borrow::Cow;
use std::convert::Infallible;
use std::mem;
use std::pin::Pin;

use ffi::{
	ByteList, IntervalList, JumpMode, LevelList, State, StateBuffer, StateList, Status, SymbolList,
	SymbolReader, Text, WordList,
};
use mata_core::nft::{DontCare, WrongSinks};
use mata_core::{Automaton, Key, Transducer};
use mata_types::{Interval, IntervalSet, Level, LevelError, Levels, Limits, Symbol};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	nft_add_unified_final as interval_nft_add_unified_final,
	nft_add_unified_initial as interval_nft_add_unified_initial,
	nft_contains_jumps as interval_nft_contains_jumps, nft_from_flat as interval_nft_from_flat,
	nft_has_epsilon_cycle as interval_nft_has_epsilon_cycle,
	nft_insert_identity as interval_nft_insert_identity,
	nft_insert_level as interval_nft_insert_level, nft_insert_levels as interval_nft_insert_levels,
	nft_insert_transition_of_length as interval_nft_insert_transition_of_length,
	nft_insert_transitions as interval_nft_insert_transitions,
	nft_insert_word as interval_nft_insert_word, nft_invert_levels as interval_nft_invert_levels,
	nft_is_deterministic as interval_nft_is_deterministic,
	nft_one_letter as interval_nft_one_letter, nft_project_out as interval_nft_project_out,
	nft_project_to as interval_nft_project_to, nft_remove_epsilon as interval_nft_remove_epsilon,
	nft_revert as interval_nft_revert, nft_trim as interval_nft_trim,
	nft_trim_renaming as interval_nft_trim_renaming,
};
use crate::bridge::{Items, Shared, assign_old_states};
use crate::parser::Symbols;
use crate::status::{Failure, report, try_report};
use crate::{IntervalNft, Nft};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// How a transition that passes over levels is read.
	#[namespace = "mata::nft"]
	#[repr(u8)]
	#[derive(Debug)]
	enum JumpMode {
		/// It reads its symbol from each of the levels.
		RepeatSymbol,
		/// It reads its symbol from the first level and any one symbol from each of the others.
		AppendDontCares,
		/// There are no such transitions.
		NoJump,
	}

	extern "C++" {
		include!("../text.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type ByteList<'a> = crate::bridge::Items<'a, u8>;
		type Interval = crate::Interval;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type Level = crate::bridge::Shared<mata_types::Level>;
		type LevelList<'a> = crate::bridge::Items<'a, mata_types::Level>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type State = crate::bridge::Shared<crate::State>;
		type StateBuffer = crate::bridge::StateBuffer;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type SymbolReader = crate::parser::ffi::SymbolReader;
		type Text<'a> = crate::bridge::Text<'a>;
		type WordList<'a> = crate::bridge::Items<'a, crate::bridge::Items<'a, mata_types::Symbol>>;
	}

	unsafe extern "C++" {
		#[namespace = "mata::nft"]
		type JumpMode;
	}

	// The second function of each pair does the same for a transducer over intervals.
	extern "Rust" {
		/// Stores the transducer whose first tape reads the words of `automaton`. The others read the same, or the symbol in
		/// `next_symbol`, if there is one, for each symbol.
		fn nft_from_nfa(
			automaton: &Automaton,
			num_levels: usize,
			next_symbol: SymbolList,
			mode: JumpMode,
			nft: &mut Nft,
		) -> Status;

		/// Stores the transducer with the states and transitions of `automaton`, which reads the symbols of `num_levels`
		/// tapes in turns and is left empty.
		fn nft_from_flat(automaton: &mut Automaton, num_levels: usize, nft: &mut Nft) -> Status;
		#[cxx_name = "nft_from_flat"]
		fn interval_nft_from_flat(
			automaton: &mut IntervalNfa,
			num_levels: usize,
			nft: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer with `label` in place of every label but `EPSILON` that is read from a level not among
		/// `kept`.
		fn nft_one_letter(nft: &Nft, kept: LevelList, label: u32, result: &mut Nft) -> Status;
		#[cxx_name = "nft_one_letter"]
		fn interval_nft_one_letter(
			nft: &IntervalNft,
			kept: LevelList,
			label: Interval,
			result: &mut IntervalNft,
		) -> Status;

		/// Removes the states that are on no accepting run.
		fn nft_trim(nft: &mut Nft) -> Status;
		#[cxx_name = "nft_trim"]
		fn interval_nft_trim(nft: &mut IntervalNft) -> Status;

		/// Does the same as `nft_trim` and stores the old number of each state that stays.
		fn nft_trim_renaming(nft: &mut Nft, old_states: Pin<&mut StateBuffer>) -> Status;
		#[cxx_name = "nft_trim_renaming"]
		fn interval_nft_trim_renaming(
			nft: &mut IntervalNft,
			old_states: Pin<&mut StateBuffer>,
		) -> Status;

		/// Removes the states from which no run reaches a final state, and stores the old number of each state that stays.
		fn nft_trim_reachable(nft: &mut Nft, old_states: Pin<&mut StateBuffer>) -> Status;

		/// Adds a state with the transitions of all initial states, which becomes the only initial state.
		fn nft_add_unified_initial(nft: &mut Nft) -> Status;
		#[cxx_name = "nft_add_unified_initial"]
		fn interval_nft_add_unified_initial(nft: &mut IntervalNft) -> Status;

		/// Adds a state with transitions from all states that have one to a final state, which becomes the only final
		/// state.
		fn nft_add_unified_final(nft: &mut Nft) -> Status;
		#[cxx_name = "nft_add_unified_final"]
		fn interval_nft_add_unified_final(nft: &mut IntervalNft) -> Status;

		/// Stores whether some transition passes over a level.
		fn nft_contains_jumps(nft: &Nft, contains_jumps: &mut bool) -> Status;
		#[cxx_name = "nft_contains_jumps"]
		fn interval_nft_contains_jumps(nft: &IntervalNft, contains_jumps: &mut bool) -> Status;

		/// Fails unless every state has a level below their number, the initial and the final states are on level 0, and
		/// every transition leads to a higher level or to level 0. The message starts with the name of the operation.
		fn nft_check_levels(nft: &Nft, operation: Text) -> Status;

		/// Stores whether `nft_unwind_jumps` would change nothing.
		fn nft_is_unwound(nft: &Nft, replacements: SymbolList, is_unwound: &mut bool) -> Status;

		/// Replaces every transition that passes over levels by a path with a state on each of them.
		///
		/// A transition under `DONT_CARE` becomes one under each of the sorted `replacements`, but it stays if `DONT_CARE`
		/// is the only one. The call fails like `nft_check_levels`.
		fn nft_unwind_jumps(
			nft: &mut Nft,
			mode: JumpMode,
			replacements: SymbolList,
			operation: Text,
		) -> Status;

		/// Lets transitions pass over the states after level 0 whose transitions all have one symbol, where they read the
		/// same.
		///
		/// The states stay. The call fails like `nft_check_levels`.
		fn nft_wind_jumps(nft: &mut Nft, mode: JumpMode) -> Status;

		/// Adds a path from `source` to the only `target` that reads the word from the level of `source` and the levels
		/// after it in turns. Without a target, it leads to a new state on the same level. Stores the state at its end.
		fn nft_insert_word(
			nft: &mut Nft,
			source: State,
			word: SymbolList,
			target: StateList,
			end: &mut State,
		) -> Status;
		#[cxx_name = "nft_insert_word"]
		fn interval_nft_insert_word(
			nft: &mut IntervalNft,
			source: State,
			word: IntervalList,
			target: StateList,
			end: &mut State,
		) -> Status;

		/// Does the same for a path that reads one of the words from each level.
		fn nft_insert_words(
			nft: &mut Nft,
			source: State,
			words: WordList,
			target: StateList,
			end: &mut State,
		) -> Status;
		#[cxx_name = "nft_insert_words"]
		fn interval_nft_insert_words(
			nft: &mut IntervalNft,
			source: State,
			words: WordList,
			target: StateList,
			end: &mut State,
		) -> Status;

		/// Adds a loop from `state` for each of the labels, which reads a symbol of the label from every level. It is the
		/// same symbol if the loop is one transition.
		fn nft_insert_identity(
			nft: &mut Nft,
			state: State,
			labels: SymbolList,
			mode: JumpMode,
		) -> Status;
		#[cxx_name = "nft_insert_identity"]
		fn interval_nft_insert_identity(
			nft: &mut IntervalNft,
			state: State,
			labels: IntervalList,
			mode: JumpMode,
		) -> Status;

		/// Adds a transition from `source` that reads `label` from `length` levels, or a path if there are no jumps.
		/// Stores the new state at its end, or `source` if `length` is 0.
		fn nft_insert_transition_of_length(
			nft: &mut Nft,
			source: State,
			label: u32,
			length: usize,
			mode: JumpMode,
			end: &mut State,
		) -> Status;
		#[cxx_name = "nft_insert_transition_of_length"]
		fn interval_nft_insert_transition_of_length(
			nft: &mut IntervalNft,
			source: State,
			label: Interval,
			length: usize,
			mode: JumpMode,
			end: &mut State,
		) -> Status;

		/// Adds transitions from `source` that read `label` to all `targets`, which are on one level, or a path to them if
		/// there are no jumps.
		fn nft_insert_transitions(
			nft: &mut Nft,
			source: State,
			label: u32,
			targets: StateList,
			mode: JumpMode,
		) -> Status;
		#[cxx_name = "nft_insert_transitions"]
		fn interval_nft_insert_transitions(
			nft: &mut IntervalNft,
			source: State,
			label: Interval,
			targets: StateList,
			mode: JumpMode,
		) -> Status;

		/// Adds a transition from `source` to `target` under the symbol with a name, or a path if the name stands for
		/// different symbols on the levels.
		fn nft_insert_named_transition(
			nft: &mut Nft,
			source: State,
			name: Text,
			target: State,
			symbols: Pin<&mut SymbolReader>,
		) -> Status;

		/// Stores the transducer without the tapes of `levels`.
		///
		/// The call fails if there are no `levels`, if no other level is left, if the transducer does not have one of them,
		/// or if the level of a state is not below their number.
		fn nft_project_out(
			nft: &Nft,
			levels: LevelList,
			mode: JumpMode,
			result: &mut Nft,
		) -> Status;
		#[cxx_name = "nft_project_out"]
		fn interval_nft_project_out(
			nft: &IntervalNft,
			levels: LevelList,
			mode: JumpMode,
			result: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer with only the tapes of `levels`.
		///
		/// The call fails if there are no `levels`, if the transducer does not have one of them, or if the level of a state
		/// is not below their number.
		fn nft_project_to(nft: &Nft, levels: LevelList, mode: JumpMode, result: &mut Nft)
		-> Status;
		#[cxx_name = "nft_project_to"]
		fn interval_nft_project_to(
			nft: &IntervalNft,
			levels: LevelList,
			mode: JumpMode,
			result: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer with a new tape for every item of `is_new_level` that is not 0, on which it reads any
		/// symbols.
		///
		/// Every other item stands for one of the old tapes. The call fails if they are not as many as the levels of the
		/// transducer, or if the level of a state is not below their number.
		fn nft_insert_levels(
			nft: &Nft,
			is_new_level: ByteList,
			mode: JumpMode,
			result: &mut Nft,
		) -> Status;
		#[cxx_name = "nft_insert_levels"]
		fn interval_nft_insert_levels(
			nft: &IntervalNft,
			is_new_level: ByteList,
			mode: JumpMode,
			result: &mut IntervalNft,
		) -> Status;

		/// Does the same for the new tape `new_level` only. If the transducer has fewer levels, the ones before it are new
		/// too.
		///
		/// The call fails if the level of a state is not below the number of levels, or if there are too many.
		fn nft_insert_level(
			nft: &Nft,
			new_level: Level,
			mode: JumpMode,
			result: &mut Nft,
		) -> Status;
		#[cxx_name = "nft_insert_level"]
		fn interval_nft_insert_level(
			nft: &IntervalNft,
			new_level: Level,
			mode: JumpMode,
			result: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer whose runs are those of `nft` from the end to the start.
		fn nft_revert(nft: &Nft, result: &mut Nft) -> Status;
		#[cxx_name = "nft_revert"]
		fn interval_nft_revert(nft: &IntervalNft, result: &mut IntervalNft) -> Status;

		/// Stores the transducer with the tapes in the opposite order. The call fails like `nft_check_levels`.
		fn nft_invert_levels(nft: &Nft, mode: JumpMode, result: &mut Nft) -> Status;
		#[cxx_name = "nft_invert_levels"]
		fn interval_nft_invert_levels(
			nft: &IntervalNft,
			mode: JumpMode,
			result: &mut IntervalNft,
		) -> Status;

		/// Removes rounds through all levels that read nothing under `epsilon`, but keeps all states.
		fn nft_remove_epsilon(nft: &mut Nft, epsilon: u32) -> Status;
		#[cxx_name = "nft_remove_epsilon"]
		fn interval_nft_remove_epsilon(nft: &mut IntervalNft, epsilon: u32) -> Status;

		/// Stores whether some run under `EPSILON` comes back to its first state.
		fn nft_has_epsilon_cycle(nft: &Nft, has_cycle: &mut bool) -> Status;
		#[cxx_name = "nft_has_epsilon_cycle"]
		fn interval_nft_has_epsilon_cycle(nft: &IntervalNft, has_cycle: &mut bool) -> Status;
	}

	// The second function of each pair does the same for a transducer over intervals. There, `symbols` can be in any
	// order, and an empty list stands for the symbols that it uses.
	extern "Rust" {
		/// Stores whether the transducer has one initial state and at most one next state for every state and symbol.
		fn nft_is_deterministic(nft: &Nft, is_deterministic: &mut bool) -> Status;
		#[cxx_name = "nft_is_deterministic"]
		fn interval_nft_is_deterministic(nft: &IntervalNft, is_deterministic: &mut bool) -> Status;

		/// Stores whether every reachable state has a transition under each of the sorted `symbols`. It is an error if one
		/// has a transition under another symbol.
		fn nft_is_complete(nft: &Nft, symbols: SymbolList, is_complete: &mut bool) -> Status;
		#[cxx_name = "nft_is_complete"]
		fn interval_nft_is_complete(
			nft: &IntervalNft,
			symbols: IntervalList,
			is_complete: &mut bool,
		) -> Status;

		/// Adds a transition to a sink wherever a state has none under one of the sorted `symbols`, and stores whether there
		/// was such a state.
		///
		/// There is one sink for each level. Without any `sinks`, they are new states, which the transducer gets also if no
		/// transition leads to them.
		fn nft_make_complete(
			nft: &mut Nft,
			symbols: SymbolList,
			sinks: StateList,
			is_changed: &mut bool,
		) -> Status;
		#[cxx_name = "nft_make_complete"]
		fn interval_nft_make_complete(
			nft: &mut IntervalNft,
			symbols: IntervalList,
			sinks: StateList,
			is_changed: &mut bool,
		) -> Status;
	}
}

impl From<JumpMode> for mata_core::nft::JumpMode {
	fn from(mode: JumpMode) -> mata_core::nft::JumpMode {
		match mode {
			JumpMode::AppendDontCares => mata_core::nft::JumpMode::AppendDontCares,
			JumpMode::NoJump => mata_core::nft::JumpMode::NoJump,
			_ => mata_core::nft::JumpMode::RepeatSymbol,
		}
	}
}

/// What the sorted replacements for `DONT_CARE` mean, which stays if it is its own only replacement.
pub(crate) fn dont_care(replacements: &[Symbol]) -> DontCare<'_> {
	if replacements == [Symbol::DONT_CARE] {
		DontCare::Keep
	} else {
		DontCare::Replace(replacements)
	}
}

/// The most states, transitions or symbols of a result that has some of them for each of `num_levels` levels.
///
/// The numbers are those of the C++ headers. With few levels, a result is not much larger than what it is made from.
pub(crate) fn max_size(num_levels: usize) -> Option<usize> {
	const MAX_FEW_LEVELS: usize = 1024;
	const MAX_SIZE_WITH_MANY_LEVELS: usize = 1 << 24;

	(num_levels > MAX_FEW_LEVELS).then_some(MAX_SIZE_WITH_MANY_LEVELS)
}

/// The limits for an automaton of this size.
pub(crate) fn limits(num_levels: usize) -> Limits {
	max_size(num_levels).map_or(Limits::NONE, |max_size| {
		Limits::new().max_states(max_size).max_transitions(max_size)
	})
}

/// The failure of an operation, with whose name the message starts.
pub(crate) fn failure(operation: &[u8], error: impl Into<Failure>) -> Failure {
	error.into().within(&String::from_utf8_lossy(operation))
}

/// Fails unless the levels follow the rules of a transducer. The message starts with the name of the operation.
pub(crate) fn check_levels<K: Key>(nft: &Transducer<K>, operation: &[u8]) -> Result<(), Failure> {
	nft.check_levels()
		.map_err(|error| failure(operation, error))
}

/// The error for the key of a label, which a symbol always has.
impl From<Infallible> for Failure {
	fn from(error: Infallible) -> Failure {
		match error {}
	}
}

fn nft_from_nfa(
	automaton: &crate::Automaton,
	num_levels: usize,
	next_symbol: SymbolList,
	mode: JumpMode,
	nft: &mut Nft,
) -> Status {
	try_report(|| {
		let next_symbol = next_symbol.first().copied();
		let limits = limits(num_levels);
		*nft = Nft::from_nfa_as(automaton, num_levels, next_symbol, mode.into(), &limits)?;

		Ok(())
	})
}

fn nft_from_flat<K: Key>(
	automaton: &mut Automaton<K>,
	num_levels: usize,
	nft: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		*nft = Transducer::from_interleaved(mem::take(automaton), num_levels).map_err(not_flat)?;
		Ok(())
	})
}

fn not_flat(error: LevelError) -> Failure {
	let reason = match error {
		LevelError::Ambiguous { .. } => "a state has more possible levels",
		LevelError::Final { .. } => "final state is not at level 0",
		_ => return error.into(),
	};

	Failure::runtime(format_args!(
		"Creating Nft from Nfa that does not represent a valid Nft ({reason}) in \
			 mata::nft::Nft::from_nfa_with_levels_advancing()"
	))
}

fn nft_one_letter<K: Key>(
	nft: &Transducer<K>,
	kept: LevelList,
	label: impl TryInto<K, Error: Into<Failure>>,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		let key = label
			.try_into()
			.map_err(|error| error.into().within("NftIntv"))?;

		*result = nft.one_letter_transducer(key, |level| kept.contains(&level));

		Ok(())
	})
}

fn nft_trim<K: Key>(nft: &mut Transducer<K>) -> Status {
	report(|| {
		nft.trim();
	})
}

fn nft_trim_renaming<K: Key>(nft: &mut Transducer<K>, old_states: Pin<&mut StateBuffer>) -> Status {
	report(|| assign_old_states(old_states, &nft.trim()))
}

fn nft_trim_reachable(nft: &mut Nft, old_states: Pin<&mut StateBuffer>) -> Status {
	report(|| assign_old_states(old_states, &nft.trim_reachable()))
}

fn nft_add_unified_initial<K: Key>(nft: &mut Transducer<K>) -> Status {
	report(|| {
		nft.add_unified_initial();
	})
}

fn nft_add_unified_final<K: Key>(nft: &mut Transducer<K>) -> Status {
	report(|| {
		nft.add_unified_final();
	})
}

fn nft_contains_jumps<K: Key>(nft: &Transducer<K>, contains_jumps: &mut bool) -> Status {
	report(|| *contains_jumps = nft.has_jumps())
}

fn nft_check_levels(nft: &Nft, operation: Text) -> Status {
	try_report(|| check_levels(nft, &operation))
}

fn nft_is_unwound(nft: &Nft, replacements: SymbolList, is_unwound: &mut bool) -> Status {
	report(|| *is_unwound = nft.is_unwound(dont_care(&replacements)))
}

fn nft_unwind_jumps(
	nft: &mut Nft,
	mode: JumpMode,
	replacements: SymbolList,
	operation: Text,
) -> Status {
	try_report(|| {
		check_levels(nft, &operation)?;
		let limits = limits(nft.levels().num_levels());

		Ok(nft.unwind_jumps_as(mode.into(), dont_care(&replacements), &limits)?)
	})
}

fn nft_wind_jumps(nft: &mut Nft, mode: JumpMode) -> Status {
	try_report(|| {
		check_levels(nft, b"wind_jumps_inplace")?;
		nft.wind_jumps_as(mode.into());

		Ok(())
	})
}

fn nft_insert_word<'a, K: Key>(
	nft: &mut Transducer<K>,
	source: State,
	word: impl TryInto<Cow<'a, [K]>, Error: Into<Failure>>,
	target: StateList,
	end: &mut State,
) -> Status {
	try_report(|| {
		let word = word.try_into().map_err(Into::into)?;

		let target = target.first().copied();
		**end = nft.insert_loop(*source, word.iter().copied(), target)?;

		Ok(())
	})
}

fn nft_insert_words(
	nft: &mut Nft,
	source: State,
	words: WordList,
	target: StateList,
	end: &mut State,
) -> Status {
	insert_words(nft, source, words.iter().map(Items::items), target, end)
}

fn interval_nft_insert_words(
	nft: &mut IntervalNft,
	source: State,
	words: WordList,
	target: StateList,
	end: &mut State,
) -> Status {
	let words = words
		.iter()
		.map(|word| word.iter().copied().map(Interval::from).collect::<Vec<_>>());

	insert_words(nft, source, words, target, end)
}

fn insert_words<K: Key>(
	nft: &mut Transducer<K>,
	source: State,
	words: impl Iterator<Item: AsRef<[K]>>,
	target: StateList,
	end: &mut State,
) -> Status {
	try_report(|| {
		let words = words.collect::<Vec<_>>();
		let target = target.first().copied();
		let limits = limits(nft.levels().num_levels());
		**end = nft.insert_loop_of_words(*source, &words, target, &limits)?;

		Ok(())
	})
}

fn nft_insert_identity<'a, K: Key>(
	nft: &mut Transducer<K>,
	state: State,
	labels: impl TryInto<Cow<'a, [K]>, Error: Into<Failure>>,
	mode: JumpMode,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let limits = limits(nft.levels().num_levels());
		let labels = labels.try_into().map_err(Into::into)?;

		Ok(nft.insert_identity_as(*state, &labels, mode.into(), &limits)?)
	})
}

fn nft_insert_transition_of_length<K: Key>(
	nft: &mut Transducer<K>,
	source: State,
	label: impl TryInto<K, Error: Into<Failure>>,
	length: usize,
	mode: JumpMode,
	end: &mut State,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let key = label.try_into().map_err(Into::into)?;
		let limits = limits(nft.levels().num_levels());
		**end = nft.add_transition_of_length_as(*source, key, length, mode.into(), &limits)?;

		Ok(())
	})
}

fn nft_insert_transitions<K: Key>(
	nft: &mut Transducer<K>,
	source: State,
	label: impl TryInto<K, Error: Into<Failure>>,
	targets: StateList,
	mode: JumpMode,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let key = label.try_into().map_err(Into::into)?;
		let limits = limits(nft.levels().num_levels());

		Ok(nft.insert_transitions_as(*source, key, targets.iter(), mode.into(), &limits)?)
	})
}

fn nft_insert_named_transition(
	nft: &mut Nft,
	source: State,
	name: Text,
	target: State,
	symbols: Pin<&mut SymbolReader>,
) -> Status {
	try_report(|| {
		let name = name.str()?;
		Ok(nft.insert_named_transition(*source, name, *target, &mut Symbols::from(symbols))?)
	})
}

fn nft_project_out<K: Key>(
	nft: &Transducer<K>,
	levels: LevelList,
	mode: JumpMode,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		nft.levels().check_range()?;

		*result = nft
			.read_as(mode.into())
			.project_out(&levels)
			.map_err(Failure::invalid)?;

		Ok(())
	})
}

fn nft_project_to<K: Key>(
	nft: &Transducer<K>,
	levels: LevelList,
	mode: JumpMode,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		nft.levels().check_range()?;

		*result = nft
			.read_as(mode.into())
			.project_to(&levels)
			.map_err(Failure::invalid)?;

		Ok(())
	})
}

fn nft_insert_levels<K: Key>(
	nft: &Transducer<K>,
	is_new_level: ByteList,
	mode: JumpMode,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		let new_levels = new_levels(&is_new_level, nft.levels())?;

		*result = nft
			.read_as(mode.into())
			.with_inserted_levels(&new_levels)
			.map_err(Failure::invalid)?;

		Ok(())
	})
}

/// The numbers of the new levels of a transducer with the old `levels`, if it can get them.
fn new_levels(is_new_level: &[u8], levels: &Levels) -> Result<Vec<Level>, Failure> {
	let new_levels = (0..)
		.zip(is_new_level)
		.filter(|&(_, &is_new)| is_new != 0)
		.map(|(level, _)| Level::new(level))
		.collect::<Vec<_>>();

	let num_levels = levels.num_levels();
	let num_old_levels = is_new_level.len() - new_levels.len();

	if num_old_levels != num_levels || num_levels == 0 {
		return Err(Failure::invalid(format_args!(
			"insert_levels: the mask has {num_old_levels} old levels for {num_levels} levels"
		)));
	}

	levels.check_range()?;

	Ok(new_levels)
}

fn nft_insert_level<K: Key>(
	nft: &Transducer<K>,
	new_level: Shared<Level>,
	mode: JumpMode,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		if nft.levels().num_levels() == 0 {
			return Err(LevelError::NoLevels.into());
		}

		nft.levels().check_range()?;
		*result = nft.read_as(mode.into()).with_inserted_level(*new_level)?;

		Ok(())
	})
}

fn nft_revert<K: Key>(nft: &Transducer<K>, result: &mut Transducer<K>) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		*result = nft.reverted();

		Ok(())
	})
}

fn nft_invert_levels<K: Key>(
	nft: &Transducer<K>,
	mode: JumpMode,
	result: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		check_levels(nft, b"invert_levels")?;
		*result = nft.read_as(mode.into()).inverted();

		Ok(())
	})
}

fn nft_remove_epsilon<K: Key>(nft: &mut Transducer<K>, epsilon: u32) -> Status {
	report(|| nft.remove_epsilon(epsilon))
}

fn nft_has_epsilon_cycle<K: Key>(nft: &Transducer<K>, has_cycle: &mut bool) -> Status {
	report(|| *has_cycle = nft.has_epsilon_cycle())
}

impl From<WrongSinks> for Failure {
	fn from(error: WrongSinks) -> Failure {
		Failure::invalid(error)
	}
}

fn nft_is_deterministic<K: Key>(nft: &Transducer<K>, is_deterministic: &mut bool) -> Status {
	report(|| *is_deterministic = nft.is_deterministic())
}

fn nft_is_complete(nft: &Nft, symbols: SymbolList, is_complete: &mut bool) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		*is_complete = nft.is_complete(&symbols).map_err(Failure::runtime)?;

		Ok(())
	})
}

/// The symbols to complete a transducer with, by default those that it uses.
fn symbols_or_used(nft: &IntervalNft, symbols: &IntervalList) -> Result<IntervalSet, Failure> {
	if symbols.is_empty() {
		return Ok(nft.used_symbols(None));
	}

	symbols
		.intervals()
		.map_err(|error| Failure::from(error).within("NftIntv"))
}

fn interval_nft_is_complete(
	nft: &IntervalNft,
	symbols: IntervalList,
	is_complete: &mut bool,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		*is_complete = nft
			.is_complete(&symbols_or_used(nft, &symbols)?)
			.map_err(Failure::runtime)?;

		Ok(())
	})
}

fn nft_make_complete(
	nft: &mut Nft,
	symbols: SymbolList,
	sinks: StateList,
	is_changed: &mut bool,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		if sinks.is_empty() {
			let limits = limits(nft.levels().num_levels());
			*is_changed = nft.make_complete_within(&symbols, &limits)?.is_some();

			if !*is_changed {
				nft.add_state_on_each_level(&limits)?;
			}
		} else {
			*is_changed = nft.make_complete_with(&symbols, &sinks)?;
		}

		Ok(())
	})
}

fn interval_nft_make_complete(
	nft: &mut IntervalNft,
	symbols: IntervalList,
	sinks: StateList,
	is_changed: &mut bool,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let symbols = symbols_or_used(nft, &symbols)?;

		if sinks.is_empty() {
			let limits = limits(nft.levels().num_levels());
			*is_changed = nft.make_complete_within(&symbols, &limits)?.is_some();

			if !*is_changed {
				nft.add_state_on_each_level(&limits)?;
			}
		} else {
			*is_changed = nft.make_complete_with(&symbols, &sinks)?;
		}

		Ok(())
	})
}
