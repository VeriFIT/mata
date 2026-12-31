//! Unions, concatenations, powers, quotients and differences of languages, and one order for markers.

use std::mem;

use ffi::{DifferenceObserver, Status, SymbolList};
use mata_core::nfa::Epsilon;
use mata_core::{Automaton, Key, Nfa, Transducer};
use mata_types::{Level, Levels, Symbol};
use ref_cast::RefCast as _;

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	concatenate as interval_concatenate,
	concatenate_and_remove_epsilon as interval_concatenate_and_remove_epsilon,
	concatenate_over as interval_concatenate_over, nft_concatenate as interval_nft_concatenate,
	nft_concatenate_and_remove_epsilon as interval_nft_concatenate_and_remove_epsilon,
	nft_concatenate_over as interval_nft_concatenate_over, nft_power as interval_nft_power,
	nft_unite as interval_nft_unite, order_adjacent_markers as interval_order_adjacent_markers,
	power as interval_power, unite as interval_unite,
};
use crate::State;
use crate::bridge::Shared;
use crate::determinize::go_on_if;
use crate::product::from_symbol;
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type State = crate::bridge::Shared<crate::State>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
	}

	unsafe extern "C++" {
		/// Gets the sets of states of the two automata that the newest state of a difference stands for, the state and the
		/// difference so far, and says whether to go on.
		type DifferenceObserver;
		fn call(
			self: &DifferenceObserver,
			included: StateList,
			excluded: StateList,
			state: State,
			difference: &Automaton,
		) -> bool;
	}

	// The other functions of a name do the same over intervals and for transducers, whose words are tuples of words. An
	// automaton that is left empty keeps its number of levels.
	extern "Rust" {
		/// Makes `automaton` accept the words of `other` too, and leaves `other` empty.
		fn unite(automaton: &mut Automaton, other: &mut Automaton) -> Status;
		#[cxx_name = "unite"]
		fn interval_unite(automaton: &mut IntervalNfa, other: &mut IntervalNfa) -> Status;
		#[cxx_name = "unite"]
		fn nft_unite(nft: &mut Nft, other: &mut Nft) -> Status;
		#[cxx_name = "unite"]
		fn interval_nft_unite(nft: &mut IntervalNft, other: &mut IntervalNft) -> Status;

		/// Makes `automaton` accept its words followed by words of `other`, and leaves `other` empty.
		fn concatenate(automaton: &mut Automaton, other: &mut Automaton) -> Status;
		#[cxx_name = "concatenate"]
		fn interval_concatenate(automaton: &mut IntervalNfa, other: &mut IntervalNfa) -> Status;
		#[cxx_name = "concatenate"]
		fn nft_concatenate(nft: &mut Nft, other: &mut Nft) -> Status;
		#[cxx_name = "concatenate"]
		fn interval_nft_concatenate(nft: &mut IntervalNft, other: &mut IntervalNft) -> Status;

		/// Connects the final states of `automaton` with the initial states of `other` by transitions or paths under
		/// `epsilon`, and leaves `other` empty.
		fn concatenate_over(
			automaton: &mut Automaton,
			other: &mut Automaton,
			epsilon: u32,
		) -> Status;
		#[cxx_name = "concatenate_over"]
		fn interval_concatenate_over(
			automaton: &mut IntervalNfa,
			other: &mut IntervalNfa,
			epsilon: u32,
		) -> Status;
		#[cxx_name = "concatenate_over"]
		fn nft_concatenate_over(nft: &mut Nft, other: &mut Nft, epsilon: u32) -> Status;
		#[cxx_name = "concatenate_over"]
		fn interval_nft_concatenate_over(
			nft: &mut IntervalNft,
			other: &mut IntervalNft,
			epsilon: u32,
		) -> Status;

		/// Does the same as `concatenate`, and removes the transitions under `epsilon`, which read nothing, and the states
		/// at the end that are left without transitions. A transducer keeps these states.
		fn concatenate_and_remove_epsilon(
			automaton: &mut Automaton,
			other: &mut Automaton,
			epsilon: u32,
		) -> Status;
		#[cxx_name = "concatenate_and_remove_epsilon"]
		fn interval_concatenate_and_remove_epsilon(
			automaton: &mut IntervalNfa,
			other: &mut IntervalNfa,
			epsilon: u32,
		) -> Status;
		#[cxx_name = "concatenate_and_remove_epsilon"]
		fn nft_concatenate_and_remove_epsilon(
			nft: &mut Nft,
			other: &mut Nft,
			epsilon: u32,
		) -> Status;
		#[cxx_name = "concatenate_and_remove_epsilon"]
		fn interval_nft_concatenate_and_remove_epsilon(
			nft: &mut IntervalNft,
			other: &mut IntervalNft,
			epsilon: u32,
		) -> Status;

		/// Stores the automaton of the words that consist of `exponent` words of `automaton`, which is left empty.
		fn power(automaton: &mut Automaton, exponent: u32, power: &mut Automaton) -> Status;
		#[cxx_name = "power"]
		fn interval_power(
			automaton: &mut IntervalNfa,
			exponent: u32,
			power: &mut IntervalNfa,
		) -> Status;
		#[cxx_name = "power"]
		fn nft_power(nft: &mut Nft, exponent: u32, power: &mut Nft) -> Status;
		#[cxx_name = "power"]
		fn interval_nft_power(
			nft: &mut IntervalNft,
			exponent: u32,
			power: &mut IntervalNft,
		) -> Status;

		/// Stores the automaton that accepts the words of `automaton` read backwards.
		fn revert(automaton: &Automaton, reverted: &mut Automaton) -> Status;
	}

	extern "Rust" {
		/// Removes the words of `prefixes` from the front of the words of `automaton`.
		///
		/// The symbols from `first_epsilon` on read nothing.
		fn left_quotient(
			automaton: &mut Automaton,
			prefixes: &Automaton,
			first_epsilon: u32,
		) -> Status;

		/// Removes the words of `suffixes` from the end of the words of `automaton`.
		///
		/// The symbols from `first_epsilon` on read nothing.
		fn right_quotient(
			automaton: &mut Automaton,
			suffixes: &Automaton,
			first_epsilon: u32,
		) -> Status;

		/// Stores the automaton of the words of `automaton` in which adjacent markers are in the order of `markers`.
		fn order_adjacent_markers(
			automaton: &Automaton,
			markers: SymbolList,
			ordered: &mut Automaton,
		) -> Status;
		/// Does the same over intervals.
		#[cxx_name = "order_adjacent_markers"]
		fn interval_order_adjacent_markers(
			automaton: &IntervalNfa,
			markers: SymbolList,
			ordered: &mut IntervalNfa,
		) -> Status;

		/// Stores an automaton for the words that `included` accepts and `excluded` rejects.
		fn difference(included: &Automaton, excluded: &Automaton, result: &mut Automaton)
		-> Status;

		/// Builds the difference in `result`, which is empty, until `observer` says to stop.
		fn build_difference(
			included: &Automaton,
			excluded: &Automaton,
			observer: &DifferenceObserver,
			result: &mut Automaton,
		) -> Status;

		/// Builds the difference in `result`, which is empty, until it accepts a word.
		fn build_difference_until_final(
			included: &Automaton,
			excluded: &Automaton,
			result: &mut Automaton,
		) -> Status;
	}
}

fn unite<K: Key>(automaton: &mut Automaton<K>, other: &mut Automaton<K>) -> Status {
	report(|| automaton.unite(mem::take(other)))
}

fn concatenate<K: Key>(automaton: &mut Automaton<K>, other: &mut Automaton<K>) -> Status {
	report(|| automaton.append(mem::take(other)))
}

fn concatenate_over<K: Key>(
	automaton: &mut Automaton<K>,
	other: &mut Automaton<K>,
	epsilon: u32,
) -> Status {
	report(|| automaton.append_over(mem::take(other), Symbol::new(epsilon)))
}

fn concatenate_and_remove_epsilon<K: Key>(
	automaton: &mut Automaton<K>,
	other: &mut Automaton<K>,
	epsilon: u32,
) -> Status {
	report(|| {
		let epsilon = Symbol::new(epsilon);
		let other = mem::take(other);

		if has_symbol(automaton, epsilon) || has_symbol(&other, epsilon) {
			automaton.append_over(other, epsilon);
			automaton.delta.drop_empty_entries();
			automaton.remove_epsilon(epsilon);
		} else {
			automaton.append(other);
			automaton.delta.drop_empty_entries();
		}

		automaton.delta.drop_unused_states();
	})
}

fn has_symbol<K: Key>(automaton: &Automaton<K>, symbol: Symbol) -> bool {
	let mut posts = automaton.delta.posts().iter();
	posts.any(|post| post.entry(symbol).is_some())
}

fn power<K: Key>(automaton: &mut Automaton<K>, exponent: u32, power: &mut Automaton<K>) -> Status {
	report(|| *power = mem::take(automaton).power(exponent))
}

/// Takes a transducer and leaves one without states and with the same number of levels.
fn take<K: Key>(nft: &mut Transducer<K>) -> Result<Transducer<K>, Failure> {
	let levels = Levels::empty(nft.levels().num_levels());
	let empty = Transducer::new(Automaton::new(), levels)?;

	Ok(mem::replace(nft, empty))
}

fn nft_unite<K: Key>(nft: &mut Transducer<K>, other: &mut Transducer<K>) -> Status {
	try_report(|| Ok(nft.unite(take(other)?)?))
}

fn nft_concatenate<K: Key>(nft: &mut Transducer<K>, other: &mut Transducer<K>) -> Status {
	try_report(|| Ok(nft.append(take(other)?)?))
}

fn nft_concatenate_over<K: Key>(
	nft: &mut Transducer<K>,
	other: &mut Transducer<K>,
	epsilon: u32,
) -> Status {
	try_report(|| Ok(nft.append_over(take(other)?, epsilon)?))
}

fn nft_concatenate_and_remove_epsilon<K: Key>(
	nft: &mut Transducer<K>,
	other: &mut Transducer<K>,
	epsilon: u32,
) -> Status {
	try_report(|| {
		let other = take(other)?;
		let epsilon = Symbol::new(epsilon);

		// The C++ API can put these states on any level.
		let are_on_zero = |nft: &Transducer<K>, states: &[State]| {
			states
				.iter()
				.all(|&state| nft.levels().level(state) == Level::ZERO)
		};

		let has_epsilon = !are_on_zero(nft, &nft.automaton().finals)
			|| !are_on_zero(&other, &other.automaton().initial)
			|| nft.can_read_only(epsilon)
			|| other.can_read_only(epsilon);

		if has_epsilon {
			nft.append_over(other, epsilon)?;
			nft.remove_epsilon(epsilon);
		} else {
			nft.append(other)?;
		}

		Ok(())
	})
}

fn nft_power<K: Key>(nft: &mut Transducer<K>, exponent: u32, power: &mut Transducer<K>) -> Status {
	try_report(|| {
		*power = take(nft)?.power(exponent);
		Ok(())
	})
}

fn revert(automaton: &Nfa, reverted: &mut Nfa) -> Status {
	report(|| *reverted = automaton.reverted())
}

fn left_quotient(automaton: &mut Nfa, prefixes: &Nfa, first_epsilon: u32) -> Status {
	let epsilon = from_symbol(first_epsilon);
	report(|| *automaton = mem::take(automaton).into_left_quotient(prefixes, epsilon))
}

fn right_quotient(automaton: &mut Nfa, suffixes: &Nfa, first_epsilon: u32) -> Status {
	let epsilon = from_symbol(first_epsilon);
	report(|| *automaton = mem::take(automaton).into_right_quotient(suffixes, epsilon))
}

fn order_adjacent_markers<K: Key>(
	automaton: &Automaton<K>,
	markers: SymbolList,
	ordered: &mut Automaton<K>,
) -> Status {
	report(|| *ordered = automaton.order_adjacent_markers(&markers))
}

fn difference(included: &Nfa, excluded: &Nfa, result: &mut Nfa) -> Status {
	report(|| *result = included.difference_with(excluded, Epsilon::Symbol))
}

fn build_difference(
	included: &Nfa,
	excluded: &Nfa,
	observer: &DifferenceObserver,
	result: &mut Nfa,
) -> Status {
	report(|| {
		included.difference_into(result, excluded, |new| {
			go_on_if(observer.call(
				new.included.into(),
				new.excluded.into(),
				Shared(new.state),
				Shared::ref_cast(new.difference),
			))
		});
	})
}

fn build_difference_until_final(included: &Nfa, excluded: &Nfa, result: &mut Nfa) -> Status {
	report(|| {
		*result = included.difference_while(excluded, Epsilon::Symbol, |new| {
			go_on_if(new.difference.finals.is_empty())
		});
	})
}
