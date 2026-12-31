//! Automata from words and symbols, questions about their states, and edits.

use std::pin::Pin;

use ffi::{BoolVector, Interval, IntervalList, StateBuffer, StateList, States, Status, SymbolList};
use mata_core::nfa::RandomShape;
use mata_core::{Automaton, IntervalNfa, Key, Nfa};
use mata_types::{IntervalSet, Symbol};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	accepting_path as interval_accepting_path, add_unified_final as interval_add_unified_final,
	add_unified_initial as interval_add_unified_initial,
	distances_from_initial as interval_distances_from_initial,
	distances_to_final as interval_distances_to_final, insert_word as interval_insert_word,
	is_acyclic as interval_is_acyclic, is_deterministic as interval_is_deterministic,
	is_flat as interval_is_flat, is_lang_empty as interval_is_lang_empty,
	nfa_from_word as interval_nfa_from_word, reachable_states as interval_reachable_states,
	remove_epsilon as interval_remove_epsilon, terminating_states as interval_terminating_states,
	trimmed as interval_trimmed, useful_states as interval_useful_states,
};
use crate::bridge::{assign_marks, assign_old_states, assign_states};
use crate::intervals::invalid_symbols;
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	extern "C++" {
		include!("../bridge.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type BoolVector = crate::bridge::BoolVector;
		type Interval = crate::Interval;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type State = crate::bridge::Shared<crate::State>;
		type StateBuffer = crate::bridge::StateBuffer;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type States = crate::bridge::Shared<crate::States>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
	}

	// The second function of each pair does the same for an automaton over intervals.
	extern "Rust" {
		/// Stores the automaton that accepts only `word`, whose length has to be the number of a state.
		fn nfa_from_word(word: SymbolList, result: &mut Automaton) -> Status;
		#[cxx_name = "nfa_from_word"]
		fn interval_nfa_from_word(word: SymbolList, result: &mut IntervalNfa) -> Status;

		/// Stores the automaton that accepts all words over `symbols`.
		fn nfa_from_symbols(symbols: SymbolList, result: &mut Automaton) -> Status;

		/// Stores the automaton that accepts all words over `symbols`, which can overlap.
		#[cxx_name = "nfa_from_symbols"]
		fn interval_nfa_from_symbols(symbols: IntervalList, result: &mut IntervalNfa) -> Status;

		/// Stores the random automaton of `seed` with `num_states` states and `num_finals` final ones. It has
		/// `num_transitions` transitions with each of the first `num_symbols` symbols.
		fn random_nfa(
			num_states: usize,
			num_symbols: usize,
			num_transitions: usize,
			num_finals: usize,
			seed: u32,
			result: &mut Automaton,
		) -> Status;

		/// Marks every state that a run from `initial` can reach.
		fn reachable_states(
			automaton: &Automaton,
			initial: &States,
			marks: Pin<&mut BoolVector>,
		) -> Status;
		#[cxx_name = "reachable_states"]
		fn interval_reachable_states(
			automaton: &IntervalNfa,
			initial: &States,
			marks: Pin<&mut BoolVector>,
		) -> Status;

		/// Marks every state from which a run can reach a final state.
		fn terminating_states(automaton: &Automaton, marks: Pin<&mut BoolVector>) -> Status;
		#[cxx_name = "terminating_states"]
		fn interval_terminating_states(
			automaton: &IntervalNfa,
			marks: Pin<&mut BoolVector>,
		) -> Status;

		/// Marks every state on a run from one of `initial` to one of `finals`.
		fn useful_states(
			automaton: &Automaton,
			initial: &States,
			finals: &States,
			marks: Pin<&mut BoolVector>,
		) -> Status;
		#[cxx_name = "useful_states"]
		fn interval_useful_states(
			automaton: &IntervalNfa,
			initial: &States,
			finals: &States,
			marks: Pin<&mut BoolVector>,
		) -> Status;

		/// Stores for every state the length of the shortest path to it from an initial state, or the largest number if
		/// there is none.
		fn distances_from_initial(automaton: &Automaton, lengths: Pin<&mut StateBuffer>) -> Status;
		#[cxx_name = "distances_from_initial"]
		fn interval_distances_from_initial(
			automaton: &IntervalNfa,
			lengths: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores for every state the length of the shortest path from it to a final state, or the largest number if there
		/// is none.
		fn distances_to_final(automaton: &Automaton, lengths: Pin<&mut StateBuffer>) -> Status;
		#[cxx_name = "distances_to_final"]
		fn interval_distances_to_final(
			automaton: &IntervalNfa,
			lengths: Pin<&mut StateBuffer>,
		) -> Status;

		/// Stores whether no word is accepted.
		fn is_lang_empty(automaton: &Automaton, is_empty: &mut bool) -> Status;
		#[cxx_name = "is_lang_empty"]
		fn interval_is_lang_empty(automaton: &IntervalNfa, is_empty: &mut bool) -> Status;

		/// Stores the states of a shortest accepting run, or nothing if no word is accepted.
		fn accepting_path(automaton: &Automaton, path: Pin<&mut StateBuffer>) -> Status;
		#[cxx_name = "accepting_path"]
		fn interval_accepting_path(automaton: &IntervalNfa, path: Pin<&mut StateBuffer>) -> Status;

		/// Stores whether no state that a run can reach lies on a cycle.
		fn is_acyclic(automaton: &Automaton, is_acyclic: &mut bool) -> Status;
		#[cxx_name = "is_acyclic"]
		fn interval_is_acyclic(automaton: &IntervalNfa, is_acyclic: &mut bool) -> Status;

		/// Stores whether every state that a run can reach has at most one transition to its own strongly connected
		/// component, where every symbol counts.
		fn is_flat(automaton: &Automaton, is_flat: &mut bool) -> Status;
		#[cxx_name = "is_flat"]
		fn interval_is_flat(automaton: &IntervalNfa, is_flat: &mut bool) -> Status;
	}

	// The second function of each pair does the same for an automaton over intervals. There, `symbols` can be in any
	// order, and an empty list stands for the symbols that it uses.
	extern "Rust" {
		/// Stores whether every state that a run can reach has a transition under each of the sorted `symbols`.
		fn is_complete(
			automaton: &Automaton,
			symbols: SymbolList,
			is_complete: &mut bool,
		) -> Status;
		#[cxx_name = "is_complete"]
		fn interval_is_complete(
			automaton: &IntervalNfa,
			symbols: IntervalList,
			is_complete: &mut bool,
		) -> Status;

		/// Adds a transition to the state in `sink`, or to a new state if there is none, wherever a state has none under one
		/// of the sorted `symbols`. Stores whether there was any to add.
		fn make_complete(
			automaton: &mut Automaton,
			symbols: SymbolList,
			sink: StateList,
			is_changed: &mut bool,
		) -> Status;
		#[cxx_name = "make_complete"]
		fn interval_make_complete(
			automaton: &mut IntervalNfa,
			symbols: IntervalList,
			sink: StateList,
			is_changed: &mut bool,
		) -> Status;

		/// Turns a deterministic automaton into one for the words over the sorted `symbols` that it rejects.
		///
		/// It is completed with the state in `sink` first, or with a new state if there is none.
		fn complement_deterministic(
			automaton: &mut Automaton,
			symbols: SymbolList,
			sink: StateList,
		) -> Status;
		#[cxx_name = "complement_deterministic"]
		fn interval_complement_deterministic(
			automaton: &mut IntervalNfa,
			symbols: IntervalList,
			sink: StateList,
		) -> Status;

		/// Stores the automaton with `label` in place of the label of every transition.
		fn one_letter_automaton(
			automaton: &Automaton,
			label: u32,
			result: &mut Automaton,
		) -> Status;
		#[cxx_name = "one_letter_automaton"]
		fn interval_one_letter_automaton(
			automaton: &IntervalNfa,
			label: Interval,
			result: &mut IntervalNfa,
		) -> Status;

		/// Stores the automaton that reads code points where this one reads their bytes in UTF-8.
		fn decode_utf8(automaton: &Automaton, decoded: &mut Automaton) -> Status;
		#[cxx_name = "decode_utf8"]
		fn interval_decode_utf8(automaton: &IntervalNfa, decoded: &mut IntervalNfa) -> Status;

		/// Whether there is one initial state and at most one transition from every state under every symbol.
		fn is_deterministic(automaton: &Automaton) -> bool;
		#[cxx_name = "is_deterministic"]
		fn interval_is_deterministic(automaton: &IntervalNfa) -> bool;

		/// Adds a state with the transitions of all initial states, which becomes the only initial state.
		fn add_unified_initial(automaton: &mut Automaton) -> Status;
		#[cxx_name = "add_unified_initial"]
		fn interval_add_unified_initial(automaton: &mut IntervalNfa) -> Status;

		/// Adds a state with transitions from all states that have one to a final state, which becomes the only final
		/// state.
		fn add_unified_final(automaton: &mut Automaton) -> Status;
		#[cxx_name = "add_unified_final"]
		fn interval_add_unified_final(automaton: &mut IntervalNfa) -> Status;

		/// Adds a path from `source` to `target` that reads the word.
		fn insert_word(
			automaton: &mut Automaton,
			source: State,
			word: SymbolList,
			target: State,
		) -> Status;
		#[cxx_name = "insert_word"]
		fn interval_insert_word(
			automaton: &mut IntervalNfa,
			source: State,
			word: SymbolList,
			target: State,
		) -> Status;

		/// Removes the transitions under `epsilon`, which read nothing, and the states at the end that are left without
		/// transitions.
		fn remove_epsilon(automaton: &mut Automaton, epsilon: u32) -> Status;
		#[cxx_name = "remove_epsilon"]
		fn interval_remove_epsilon(automaton: &mut IntervalNfa, epsilon: u32) -> Status;

		/// Stores the part of the automaton that lies on runs from one of `initial` to one of `finals`, and the old number
		/// of each of its states.
		fn trimmed(
			automaton: &Automaton,
			initial: &States,
			finals: &States,
			trimmed: &mut Automaton,
			old_states: Pin<&mut StateBuffer>,
		) -> Status;
		#[cxx_name = "trimmed"]
		fn interval_trimmed(
			automaton: &IntervalNfa,
			initial: &States,
			finals: &States,
			trimmed: &mut IntervalNfa,
			old_states: Pin<&mut StateBuffer>,
		) -> Status;
	}
}

fn nfa_from_word<K: Key>(word: SymbolList, result: &mut Automaton<K>) -> Status {
	report(|| *result = Automaton::from_word(word.items()))
}

fn nfa_from_symbols(symbols: SymbolList, result: &mut Nfa) -> Status {
	report(|| *result = Nfa::universal(symbols.iter().copied()))
}

fn interval_nfa_from_symbols(symbols: IntervalList, result: &mut IntervalNfa) -> Status {
	try_report(|| {
		*result = IntervalNfa::universal(symbols.intervals::<Vec<_>>()?);
		Ok(())
	})
}

fn random_nfa(
	num_states: usize,
	num_symbols: usize,
	num_transitions: usize,
	num_finals: usize,
	seed: u32,
	result: &mut Nfa,
) -> Status {
	report(|| {
		let shape = RandomShape {
			num_states,
			num_symbols,
			num_transitions,
			num_finals,
		};
		*result = Nfa::random(shape, seed);
	})
}

fn reachable_states<K: Key>(
	automaton: &Automaton<K>,
	initial: &States,
	marks: Pin<&mut BoolVector>,
) -> Status {
	report(|| {
		let reachable = automaton.reachable_marks(initial.iter());
		assign_marks(marks, reachable.as_slice().into());
	})
}

fn terminating_states<K: Key>(automaton: &Automaton<K>, marks: Pin<&mut BoolVector>) -> Status {
	report(|| {
		let terminating = automaton.terminating_marks(&automaton.finals);
		assign_marks(marks, terminating.as_slice().into());
	})
}

fn useful_states<K: Key>(
	automaton: &Automaton<K>,
	initial: &States,
	finals: &States,
	marks: Pin<&mut BoolVector>,
) -> Status {
	report(|| {
		let useful = automaton.useful_marks(initial.iter(), finals.iter());
		assign_marks(marks, useful.as_slice().into());
	})
}

fn distances_from_initial<K: Key>(
	automaton: &Automaton<K>,
	lengths: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let distances = automaton.distances_from_initial();
		assign_states(lengths, distances.as_slice().into());
	})
}

fn distances_to_final<K: Key>(automaton: &Automaton<K>, lengths: Pin<&mut StateBuffer>) -> Status {
	report(|| {
		let distances = automaton.distances_to_final();
		assign_states(lengths, distances.as_slice().into());
	})
}

fn is_lang_empty<K: Key>(automaton: &Automaton<K>, is_empty: &mut bool) -> Status {
	report(|| *is_empty = automaton.is_lang_empty())
}

fn accepting_path<K: Key>(automaton: &Automaton<K>, path: Pin<&mut StateBuffer>) -> Status {
	report(|| {
		let states = automaton.find_accepting_path().unwrap_or_default();
		assign_states(path, states.as_slice().into());
	})
}

fn is_acyclic<K: Key>(automaton: &Automaton<K>, is_acyclic: &mut bool) -> Status {
	report(|| *is_acyclic = automaton.is_acyclic())
}

fn is_flat<K: Key>(automaton: &Automaton<K>, is_flat: &mut bool) -> Status {
	report(|| *is_flat = automaton.is_flat())
}

fn is_complete(automaton: &Nfa, symbols: SymbolList, is_complete: &mut bool) -> Status {
	try_report(|| {
		*is_complete = automaton.is_complete(&symbols).map_err(Failure::runtime)?;
		Ok(())
	})
}

/// The symbols to complete an automaton with, by default those that it uses.
fn symbols_or_used(automaton: &IntervalNfa, symbols: IntervalList) -> Result<IntervalSet, Failure> {
	if symbols.is_empty() {
		Ok(automaton.used_symbols())
	} else {
		symbols.intervals().map_err(invalid_symbols)
	}
}

fn interval_is_complete(
	automaton: &IntervalNfa,
	symbols: IntervalList,
	is_complete: &mut bool,
) -> Status {
	try_report(|| {
		let symbols = symbols_or_used(automaton, symbols)?;

		*is_complete = automaton.is_complete(&symbols).map_err(Failure::runtime)?;

		Ok(())
	})
}

fn make_complete(
	automaton: &mut Nfa,
	symbols: SymbolList,
	sink: StateList,
	is_changed: &mut bool,
) -> Status {
	report(|| {
		let sink = sink.first().copied();
		*is_changed = automaton.make_complete(&symbols, sink).is_some();
	})
}

fn interval_make_complete(
	automaton: &mut IntervalNfa,
	symbols: IntervalList,
	sink: StateList,
	is_changed: &mut bool,
) -> Status {
	try_report(|| {
		let symbols = symbols_or_used(automaton, symbols)?;
		let sink = sink.first().copied();
		*is_changed = automaton.make_complete(&symbols, sink).is_some();

		Ok(())
	})
}

fn complement_deterministic(automaton: &mut Nfa, symbols: SymbolList, sink: StateList) -> Status {
	report(|| automaton.complement_deterministic(&symbols, sink.first().copied()))
}

fn interval_complement_deterministic(
	automaton: &mut IntervalNfa,
	symbols: IntervalList,
	sink: StateList,
) -> Status {
	try_report(|| {
		let symbols = symbols_or_used(automaton, symbols)?;
		automaton.complement_deterministic(&symbols, sink.first().copied());

		Ok(())
	})
}

fn one_letter_automaton(automaton: &Nfa, label: u32, result: &mut Nfa) -> Status {
	report(|| *result = automaton.one_letter_automaton(Symbol::new(label)))
}

fn interval_one_letter_automaton(
	automaton: &IntervalNfa,
	label: Interval,
	result: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		let label = label.try_into().map_err(invalid_symbols)?;
		*result = automaton.one_letter_automaton(label);

		Ok(())
	})
}

fn decode_utf8(automaton: &Nfa, decoded: &mut Nfa) -> Status {
	try_report(|| {
		*decoded = automaton.decode_utf8().map_err(Failure::invalid)?;
		Ok(())
	})
}

fn interval_decode_utf8(automaton: &IntervalNfa, decoded: &mut IntervalNfa) -> Status {
	try_report(|| {
		*decoded = automaton.decode_utf8().map_err(Failure::invalid)?;
		Ok(())
	})
}

fn is_deterministic<K: Key>(automaton: &Automaton<K>) -> bool {
	automaton.is_deterministic()
}

fn add_unified_initial<K: Key>(automaton: &mut Automaton<K>) -> Status {
	report(|| {
		automaton.add_unified_initial();
	})
}

fn add_unified_final<K: Key>(automaton: &mut Automaton<K>) -> Status {
	report(|| {
		automaton.add_unified_final();
	})
}

fn insert_word<K: Key>(
	automaton: &mut Automaton<K>,
	source: ffi::State,
	word: SymbolList,
	target: ffi::State,
) -> Status {
	try_report(|| {
		automaton
			.insert_word(*source, word.items(), *target)
			.map_err(Failure::invalid)
	})
}

fn remove_epsilon<K: Key>(automaton: &mut Automaton<K>, epsilon: u32) -> Status {
	report(|| {
		automaton.delta.drop_empty_entries();
		automaton.remove_epsilon(Symbol::new(epsilon));
		automaton.delta.drop_unused_states();
	})
}

fn trimmed<K: Key>(
	automaton: &Automaton<K>,
	initial: &States,
	finals: &States,
	trimmed: &mut Automaton<K>,
	old_states: Pin<&mut StateBuffer>,
) -> Status {
	report(|| {
		let (part, renaming) = automaton.trimmed_between(initial.iter(), finals.iter());
		*trimmed = part;

		assign_old_states(old_states, &renaming);
	})
}
