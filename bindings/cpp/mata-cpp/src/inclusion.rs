//! Inclusion, equivalence, disjointness and universality of languages.

use std::pin::Pin;

use ffi::{
	Counterexample, InclusionAlgorithm, IntervalList, IntervalNfa, JumpMode, Nft, Status,
	SymbolList,
};
use mata_core::nfa::{Distinction, Epsilon, InclusionOptions};
use mata_core::{Automaton, Key, Nfa};
use mata_types::{IntervalSet, Run, Word};

// The bridge needs a second name for the functions that also work on intervals.
use self::{are_equivalent as interval_are_equivalent, is_included as interval_is_included};
use crate::State;
use crate::bridge::NO_STATE;
use crate::intervals::invalid_symbols;
use crate::nft::{dont_care, limits};
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// How to decide the inclusion of languages.
	#[derive(Debug)]
	enum InclusionAlgorithm {
		/// By antichains of pairs of a state and a set of states.
		Antichains,
		/// By bisimulation up to congruence.
		Congruence,
	}

	unsafe extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::intervals::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		#[namespace = "mata::nft"]
		type JumpMode = crate::nft::ffi::JumpMode;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;

		/// The place for a run on which two languages differ, if the caller wants to know it.
		type Counterexample;
		fn is_wanted(self: &Counterexample) -> bool;
		fn assign(self: Pin<&mut Counterexample>, word: SymbolList, path: StateList);
	}

	// The other functions of a name do the same for automata over intervals and for transducers. A counterexample is empty
	// if there is none.
	extern "Rust" {
		/// Stores whether every word that `smaller` accepts is accepted by `bigger`. The counterexample is an accepting run
		/// of `smaller` over a word that `bigger` rejects.
		fn is_included(
			smaller: &Automaton,
			bigger: &Automaton,
			algorithm: InclusionAlgorithm,
			is_included: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		#[cxx_name = "is_included"]
		fn interval_is_included(
			smaller: &IntervalNfa,
			bigger: &IntervalNfa,
			algorithm: InclusionAlgorithm,
			is_included: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		/// A transition under `DONT_CARE` reads each of the sorted `letters`. If `DONT_CARE` is the only one of them, it
		/// is a symbol like others. Inside a jump, the path of the counterexample has the largest number.
		#[cxx_name = "is_included"]
		fn nft_is_included(
			smaller: &Nft,
			bigger: &Nft,
			mode: JumpMode,
			letters: SymbolList,
			is_included: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;

		/// Stores whether the two automata accept the same words. The counterexample is an accepting run of one of them
		/// over a word that the other one rejects.
		fn are_equivalent(
			first: &Automaton,
			second: &Automaton,
			algorithm: InclusionAlgorithm,
			are_equivalent: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		#[cxx_name = "are_equivalent"]
		fn interval_are_equivalent(
			first: &IntervalNfa,
			second: &IntervalNfa,
			algorithm: InclusionAlgorithm,
			are_equivalent: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		/// The `letters` are those of `is_included`.
		#[cxx_name = "are_equivalent"]
		fn nft_are_equivalent(
			first: &Nft,
			second: &Nft,
			mode: JumpMode,
			letters: SymbolList,
			are_equivalent: &mut bool,
		) -> Status;

		/// Stores whether no word is accepted by both automata, which read every symbol together. The counterexample is a
		/// shortest accepting run of `first` over such a word.
		fn are_disjoint(
			first: &Automaton,
			second: &Automaton,
			are_disjoint: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;

		/// Stores whether the automaton accepts every word over the sorted `symbols`. The counterexample is a word that is
		/// rejected, without a path.
		fn is_universal(
			automaton: &Automaton,
			symbols: SymbolList,
			is_universal: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		/// The symbols have no order.
		#[cxx_name = "is_universal"]
		fn interval_is_universal(
			automaton: &IntervalNfa,
			symbols: IntervalList,
			is_universal: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
		#[cxx_name = "is_universal"]
		fn nft_is_universal(
			nft: &Nft,
			symbols: SymbolList,
			is_universal: &mut bool,
			counterexample: Pin<&mut Counterexample>,
		) -> Status;
	}
}

impl InclusionAlgorithm {
	fn to_core(self) -> Result<InclusionOptions, Failure> {
		let algorithm = match self {
			InclusionAlgorithm::Antichains => mata_core::nfa::InclusionAlgorithm::Antichains,
			InclusionAlgorithm::Congruence => mata_core::nfa::InclusionAlgorithm::Congruence,
			_ => {
				return Err(Failure::invalid(
					"unknown algorithm for the inclusion of languages",
				));
			}
		};

		Ok(InclusionOptions {
			algorithm,
			epsilon: Epsilon::Symbol,
		})
	}
}

/// Stores the run that was found, or an empty one.
fn store(found: Option<Run>, counterexample: Pin<&mut Counterexample>) {
	let run = found.unwrap_or_default();
	counterexample.assign(run.word.as_slice().into(), run.path.as_slice().into());
}

fn is_included<K: Key>(
	smaller: &Automaton<K>,
	bigger: &Automaton<K>,
	algorithm: InclusionAlgorithm,
	is_included: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	try_report(|| {
		let options = algorithm.to_core()?;

		if counterexample.is_wanted() {
			let found = smaller.find_run_not_in_with(bigger, options);
			*is_included = found.is_none();
			store(found, counterexample);
		} else {
			*is_included = smaller.is_included_in_with(bigger, options);
		}

		Ok(())
	})
}

/// The run with a number at every place, as C++ code expects it.
fn without_gaps(run: Run<Option<State>>) -> Run {
	let path = run.path.into_iter();

	Run {
		word: run.word,
		path: path.map(|state| state.unwrap_or(NO_STATE)).collect(),
	}
}

fn nft_is_included(
	smaller: &Nft,
	bigger: &Nft,
	mode: JumpMode,
	letters: SymbolList,
	is_included: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	try_report(|| {
		let letters = dont_care(&letters);
		let limits = limits(smaller.levels().num_levels());
		let smaller = smaller.read_as(mode.into());

		if counterexample.is_wanted() {
			let found = smaller.find_run_not_in_within(bigger, letters, &limits)?;

			*is_included = found.is_none();
			store(found.map(without_gaps), counterexample);
		} else {
			*is_included = smaller.is_included_in_with(bigger, letters)?;
		}

		Ok(())
	})
}

fn are_equivalent<K: Key>(
	first: &Automaton<K>,
	second: &Automaton<K>,
	algorithm: InclusionAlgorithm,
	are_equivalent: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	try_report(|| {
		let options = algorithm.to_core()?;

		if counterexample.is_wanted() {
			let found = first.find_distinguishing_run_with(second, options);
			*are_equivalent = found.is_none();
			store(found.map(Distinction::into_inner), counterexample);
		} else {
			*are_equivalent = first.is_equivalent_to_with(second, options);
		}

		Ok(())
	})
}

fn nft_are_equivalent(
	first: &Nft,
	second: &Nft,
	mode: JumpMode,
	letters: SymbolList,
	are_equivalent: &mut bool,
) -> Status {
	try_report(|| {
		let first = first.read_as(mode.into());
		*are_equivalent = first.is_equivalent_to_with(second, dont_care(&letters))?;

		Ok(())
	})
}

fn are_disjoint(
	first: &Nfa,
	second: &Nfa,
	are_disjoint: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	report(|| {
		if counterexample.is_wanted() {
			let found = first.find_shortest_common_run_with(second, Epsilon::Symbol);
			*are_disjoint = found.is_none();
			store(found, counterexample);
		} else {
			*are_disjoint = first.is_disjoint_from_with(second, Epsilon::Symbol);
		}
	})
}

fn is_universal(
	automaton: &Nfa,
	symbols: SymbolList,
	is_universal: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	report(|| {
		let rejected = automaton.find_rejected_word_with(&symbols, Epsilon::Symbol);
		*is_universal = store_rejected(rejected, counterexample);
	})
}

fn interval_is_universal(
	automaton: &IntervalNfa,
	symbols: IntervalList,
	is_universal: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	try_report(|| {
		let symbols = symbols
			.intervals::<IntervalSet>()
			.map_err(invalid_symbols)?;

		let rejected = automaton.find_rejected_word_with(&symbols, Epsilon::Symbol);
		*is_universal = store_rejected(rejected, counterexample);

		Ok(())
	})
}

fn nft_is_universal(
	nft: &Nft,
	symbols: SymbolList,
	is_universal: &mut bool,
	counterexample: Pin<&mut Counterexample>,
) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		if counterexample.is_wanted() {
			let limits = limits(nft.levels().num_levels());
			let rejected = nft.find_rejected_word_within(&symbols, &limits)?;
			*is_universal = store_rejected(rejected, counterexample);
		} else {
			*is_universal = nft.is_universal(&symbols);
		}

		Ok(())
	})
}

/// Stores the rejected word if the caller wants to know it, and returns whether there is none.
fn store_rejected(rejected: Option<Word>, counterexample: Pin<&mut Counterexample>) -> bool {
	let is_universal = rejected.is_none();

	if counterexample.is_wanted() {
		let run = rejected.map(|word| Run {
			word,
			path: Vec::new(),
		});

		store(run, counterexample);
	}

	is_universal
}
