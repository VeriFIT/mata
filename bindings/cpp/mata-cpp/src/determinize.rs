//! Determinization, minimization and complementation.

use std::mem;
use std::ops::ControlFlow;
use std::pin::Pin;

use ffi::{
	Complementation, Determinization, DeterminizationReduction, DfaObserver, IntervalDfaObserver,
	IntervalList, Macrostates, Status, SubsetConstruction, SymbolList,
};
use mata_core::nfa::{
	BlockSize, ComplementOptions, Epsilon, Minimization, MinimizationOptions, NotDeterministic,
	SubsetReduction,
};
use mata_core::{Automaton, IntervalNfa, Key, Nfa, Nft};
use mata_types::IntervalSet;
use ref_cast::RefCast as _;

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	is_minimal as interval_is_minimal, minimize as interval_minimize,
	minimize_brzozowski as interval_minimize_brzozowski, minimize_dfa as interval_minimize_dfa,
};
use crate::bridge::Shared;
use crate::intervals::invalid_symbols;
use crate::nft::{dont_care, limits};
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// The algorithms for the subset construction.
	#[derive(Debug)]
	enum SubsetConstruction {
		/// The one with the table of the posts of blocks of states.
		FourRussians,
		/// The one that walks the posts of all states of a macrostate.
		Classical,
	}

	/// What is done with an automaton before it is determinized.
	#[namespace = "mata::nfa::algorithms"]
	#[repr(u8)]
	#[derive(Debug)]
	enum DeterminizationReduction {
		/// Nothing.
		None,
		/// Bisimilar states are merged.
		Bisimulation,
		/// States that simulate each other are merged, and macrostates keep no simulated states.
		Simulation,
		/// Bisimilar states are merged, and the simulation is used once the DFA gets large.
		Adaptive,
	}

	/// How to determinize an automaton.
	#[derive(Clone, Copy, Debug)]
	struct Determinization {
		/// The algorithm.
		construction: SubsetConstruction,
		/// What is done first.
		reduction: DeterminizationReduction,
		/// The number of states of a block, or 0 if the algorithm chooses it.
		block_size: u32,
	}

	/// The algorithms for the complement of a language.
	#[derive(Debug)]
	enum Complementation {
		/// Exchanges the final states of a DFA for the others.
		Classical,
		/// Does the same with the minimal DFA by the algorithm of Brzozowski.
		Brzozowski,
	}

	extern "C++" {
		include!("../results.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::intervals::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type State = crate::bridge::Shared<crate::State>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
	}

	unsafe extern "C++" {
		#[namespace = "mata::nfa::algorithms"]
		type DeterminizationReduction;

		/// Gets a DFA, its newest state and the set of that state, and says whether to go on.
		type DfaObserver;
		fn call(self: &DfaObserver, dfa: &Automaton, state: State, macrostate: StateList) -> bool;

		/// Does the same for a DFA over intervals.
		type IntervalDfaObserver;
		fn call(
			self: &IntervalDfaObserver,
			dfa: &IntervalNfa,
			state: State,
			macrostate: StateList,
		) -> bool;

		/// The sets of states that the states of a DFA stand for, if the caller wants to know them.
		type Macrostates;
		fn is_wanted(self: &Macrostates) -> bool;
		/// Makes room for more sets.
		fn reserve(self: Pin<&mut Macrostates>, count: usize);
		/// Adds the set of the next state.
		fn push(self: Pin<&mut Macrostates>, states: StateList);
		/// Passes over the next state, which has no set.
		fn skip(self: Pin<&mut Macrostates>);
	}

	// The other functions of a name do the same for automata over intervals, in any order, and for transducers.
	extern "Rust" {
		/// Stores a DFA for the words of `automaton` and the sets of states of the DFA.
		///
		/// If `is_restricted` is set, the words have only the sorted `symbols`.
		fn determinize(
			automaton: &Automaton,
			options: Determinization,
			is_restricted: bool,
			symbols: SymbolList,
			dfa: &mut Automaton,
			macrostates: Pin<&mut Macrostates>,
		) -> Status;
		#[cxx_name = "determinize"]
		fn interval_determinize(
			automaton: &IntervalNfa,
			options: Determinization,
			is_restricted: bool,
			symbols: IntervalList,
			dfa: &mut IntervalNfa,
			macrostates: Pin<&mut Macrostates>,
		) -> Status;
		/// A state that also stands for the rest of a jump has no set.
		#[cxx_name = "determinize"]
		fn nft_determinize(
			nft: &Nft,
			result: &mut Nft,
			macrostates: Pin<&mut Macrostates>,
		) -> Status;

		/// Builds the same DFA as `determinize` in the place of `dfa` and calls `observer` for each new state, until it says
		/// to stop. There cannot be a reduction.
		///
		/// The first call is for the initial state, and there is none if `automaton` has no transitions.
		fn determinize_while(
			automaton: &Automaton,
			options: Determinization,
			is_restricted: bool,
			symbols: SymbolList,
			observer: &DfaObserver,
			dfa: &mut Automaton,
		) -> Status;
		/// The construction is always the classical one.
		#[cxx_name = "determinize_while"]
		fn interval_determinize_while(
			automaton: &IntervalNfa,
			options: Determinization,
			is_restricted: bool,
			symbols: IntervalList,
			observer: &IntervalDfaObserver,
			dfa: &mut IntervalNfa,
		) -> Status;
	}

	// The second function of each pair does the same over intervals.
	extern "Rust" {
		/// Stores the minimal DFA for the language of `automaton`, or one initial state for the empty language.
		fn minimize(automaton: &Automaton, dfa: &mut Automaton) -> Status;
		#[cxx_name = "minimize"]
		fn interval_minimize(automaton: &IntervalNfa, dfa: &mut IntervalNfa) -> Status;

		/// Stores the minimal DFA for the language of `automaton`, found by the algorithm of Brzozowski.
		fn minimize_brzozowski(automaton: &Automaton, dfa: &mut Automaton) -> Status;
		#[cxx_name = "minimize_brzozowski"]
		fn interval_minimize_brzozowski(automaton: &IntervalNfa, dfa: &mut IntervalNfa) -> Status;

		/// Stores the automaton with the equivalent states of a deterministic one merged.
		fn minimize_dfa(automaton: &Automaton, dfa: &mut Automaton) -> Status;
		#[cxx_name = "minimize_dfa"]
		fn interval_minimize_dfa(automaton: &IntervalNfa, dfa: &mut IntervalNfa) -> Status;

		/// Stores whether the automaton is the minimal deterministic one for its language.
		fn is_minimal(automaton: &Automaton, is_minimal: &mut bool) -> Status;
		#[cxx_name = "is_minimal"]
		fn interval_is_minimal(automaton: &IntervalNfa, is_minimal: &mut bool) -> Status;
	}

	// The other functions of a name do the same for automata over intervals, in any order, and for transducers.
	extern "Rust" {
		/// Stores a DFA for the words over the sorted `symbols` that `automaton` does not accept.
		fn complement(
			automaton: &Automaton,
			symbols: SymbolList,
			algorithm: Complementation,
			complement: &mut Automaton,
		) -> Status;
		#[cxx_name = "complement"]
		fn interval_complement(
			automaton: &IntervalNfa,
			symbols: IntervalList,
			algorithm: Complementation,
			complement: &mut IntervalNfa,
		) -> Status;
		#[cxx_name = "complement"]
		fn nft_complement(nft: &Nft, symbols: SymbolList, complement: &mut Nft) -> Status;

		/// Replaces the automaton by its complement, for which it may use the memory of a deterministic one.
		fn complement_in_place(
			automaton: &mut Automaton,
			symbols: SymbolList,
			algorithm: Complementation,
		) -> Status;
		#[cxx_name = "complement_in_place"]
		fn interval_complement_in_place(
			automaton: &mut IntervalNfa,
			symbols: IntervalList,
			algorithm: Complementation,
		) -> Status;
	}
}

impl Determinization {
	fn to_core<K>(
		self,
		symbols: Option<&[K]>,
	) -> Result<mata_core::nfa::Determinization<'_, K>, Failure> {
		let reduction = match self.reduction {
			DeterminizationReduction::None => None,
			DeterminizationReduction::Bisimulation => Some(SubsetReduction::Bisimulation),
			DeterminizationReduction::Simulation => Some(SubsetReduction::Simulation),
			DeterminizationReduction::Adaptive => Some(SubsetReduction::Adaptive),
			_ => {
				return Err(Failure::invalid("determinize: unknown reduction"));
			}
		};

		Ok(mata_core::nfa::Determinization {
			construction: self.construction.to_core(self.block_size)?,
			reduction,
			symbols,
			epsilon: Epsilon::Symbol,
		})
	}

	/// The construction for a caller that sees every new state.
	fn observed(self) -> Result<mata_core::nfa::SubsetConstruction, Failure> {
		if self.reduction == DeterminizationReduction::None {
			return self.construction.to_core(self.block_size);
		}

		let name = match self.construction {
			SubsetConstruction::Classical => "determinize_classical",
			_ => "determinize_four_russians",
		};

		Err(Failure::invalid(format_args!(
			"{name}: a reduction cannot have a discovery callback"
		)))
	}
}

impl SubsetConstruction {
	fn to_core(self, block_size: u32) -> Result<mata_core::nfa::SubsetConstruction, Failure> {
		match self {
			SubsetConstruction::FourRussians => {
				let block_size = match block_size {
					0 => BlockSize::AUTOMATIC,
					size => BlockSize::try_from(size).map_err(|_| {
						Failure::invalid(format_args!(
							"determinize_four_russians: block size must be 0 (automatic) or a power of two between 1 and 64, \
							 got {size}"
						))
					})?,
				};

				Ok(mata_core::nfa::SubsetConstruction::FourRussians(block_size))
			}
			SubsetConstruction::Classical => Ok(mata_core::nfa::SubsetConstruction::Classical),
			_ => Err(Failure::invalid("determinize: unknown construction")),
		}
	}
}

fn determinize(
	automaton: &Nfa,
	options: Determinization,
	is_restricted: bool,
	symbols: SymbolList,
	dfa: &mut Nfa,
	macrostates: Pin<&mut Macrostates>,
) -> Status {
	try_report(|| {
		let options = options.to_core(is_restricted.then_some(&*symbols))?;
		determinize_with(automaton, options, dfa, macrostates);

		Ok(())
	})
}

fn interval_determinize(
	automaton: &IntervalNfa,
	options: Determinization,
	is_restricted: bool,
	symbols: IntervalList,
	dfa: &mut IntervalNfa,
	macrostates: Pin<&mut Macrostates>,
) -> Status {
	try_report(|| {
		let symbols = symbols
			.intervals::<IntervalSet>()
			.map_err(invalid_symbols)?;

		let options = options.to_core(is_restricted.then_some(&*symbols))?;
		determinize_with(automaton, options, dfa, macrostates);

		Ok(())
	})
}

/// Stores the DFA and the sets of its states if they are wanted.
fn determinize_with<K: Key>(
	automaton: &Automaton<K>,
	options: mata_core::nfa::Determinization<'_, K>,
	dfa: &mut Automaton<K>,
	macrostates: Pin<&mut Macrostates>,
) {
	if macrostates.is_wanted() {
		let (result, subsets) = automaton.determinize_with_subsets(options);
		*dfa = result;
		store(&subsets, macrostates);
	} else {
		*dfa = automaton.determinize_with(options);
	}
}

fn store(subsets: &mata_core::nfa::Subsets, mut macrostates: Pin<&mut Macrostates>) {
	macrostates.as_mut().reserve(subsets.len());

	for states in subsets {
		macrostates.as_mut().push(states.into());
	}
}

fn nft_determinize(nft: &Nft, result: &mut Nft, mut macrostates: Pin<&mut Macrostates>) -> Status {
	report(|| {
		if !macrostates.is_wanted() {
			*result = nft.determinize();
			return;
		}

		let (deterministic, subsets) = nft.determinize_with_subsets();
		*result = deterministic;

		for states in &subsets {
			if states.is_empty() {
				macrostates.as_mut().skip();
			} else {
				macrostates.as_mut().push(states.into());
			}
		}
	})
}

fn determinize_while(
	automaton: &Nfa,
	options: Determinization,
	is_restricted: bool,
	symbols: SymbolList,
	observer: &DfaObserver,
	dfa: &mut Nfa,
) -> Status {
	try_report(|| {
		let construction = options.observed()?;
		let symbols = is_restricted.then_some(&*symbols);

		automaton.determinize_into(dfa, construction, symbols, |dfa, state, subset| {
			go_on_if(observer.call(Shared::ref_cast(dfa), Shared(state), subset.into()))
		});

		Ok(())
	})
}

fn interval_determinize_while(
	automaton: &IntervalNfa,
	options: Determinization,
	is_restricted: bool,
	symbols: IntervalList,
	observer: &IntervalDfaObserver,
	dfa: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		// Only the errors count, since there is no other construction with an observer.
		options.observed()?;

		let symbols = symbols
			.intervals::<IntervalSet>()
			.map_err(invalid_symbols)?;

		let symbols = is_restricted.then_some(&*symbols);

		automaton.determinize_into(dfa, symbols, |dfa, state, subset| {
			go_on_if(observer.call(Shared::ref_cast(dfa), Shared(state), subset.into()))
		});

		Ok(())
	})
}

/// What an observer said in the terms of `mata-core`.
pub(crate) fn go_on_if(goes_on: bool) -> ControlFlow<()> {
	if goes_on {
		ControlFlow::Continue(())
	} else {
		ControlFlow::Break(())
	}
}

/// The text names the functions of the C++ API that accept the automaton.
impl From<NotDeterministic> for Failure {
	fn from(_: NotDeterministic) -> Failure {
		Failure::invalid(
			"mata::nfa::algorithms::minimize_hopcroft() requires a deterministic automaton; the refinement keeps one \
			 target per symbol post, so a nondeterministic input yields a different language. Call \
			 minimize_hopcroft_nondet(), use minimize() with algorithm=\"auto\" or \"hopcroft_nondet\", or \
			 determinize() and trim() the automaton first.",
		)
	}
}

const fn minimization(algorithm: Minimization) -> MinimizationOptions {
	MinimizationOptions {
		algorithm,
		epsilon: Epsilon::Symbol,
	}
}

fn minimize<K: Key>(automaton: &Automaton<K>, dfa: &mut Automaton<K>) -> Status {
	report(|| *dfa = automaton.minimize_with(minimization(Minimization::Hopcroft)))
}

fn minimize_brzozowski<K: Key>(automaton: &Automaton<K>, dfa: &mut Automaton<K>) -> Status {
	report(|| *dfa = automaton.minimize_with(minimization(Minimization::Brzozowski)))
}

fn minimize_dfa<K: Key>(automaton: &Automaton<K>, dfa: &mut Automaton<K>) -> Status {
	try_report(|| {
		(*dfa, _) = automaton.minimize_dfa()?;
		Ok(())
	})
}

fn is_minimal<K: Key>(automaton: &Automaton<K>, is_minimal: &mut bool) -> Status {
	report(|| *is_minimal = automaton.is_minimal())
}

impl Complementation {
	fn to_core(self) -> Result<ComplementOptions, Failure> {
		let algorithm = match self {
			Complementation::Classical => mata_core::nfa::Complementation::Classical,
			Complementation::Brzozowski => mata_core::nfa::Complementation::Brzozowski,
			_ => {
				return Err(Failure::invalid("complement: unknown algorithm"));
			}
		};

		Ok(ComplementOptions {
			algorithm,
			epsilon: Epsilon::Symbol,
		})
	}
}

fn complement(
	automaton: &Nfa,
	symbols: SymbolList,
	algorithm: Complementation,
	complement: &mut Nfa,
) -> Status {
	try_report(|| {
		*complement = automaton.complement_with(&symbols, algorithm.to_core()?);
		Ok(())
	})
}

fn interval_complement(
	automaton: &IntervalNfa,
	symbols: IntervalList,
	algorithm: Complementation,
	complement: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		let symbols = symbols.intervals().map_err(invalid_symbols)?;
		*complement = automaton.complement_with(&symbols, algorithm.to_core()?);

		Ok(())
	})
}

fn nft_complement(nft: &Nft, symbols: SymbolList, complement: &mut Nft) -> Status {
	try_report(|| {
		nft.levels().check_limit()?;

		let limits = limits(nft.levels().num_levels());
		*complement = nft.complement_limited(dont_care(&symbols), &limits)?;

		Ok(())
	})
}

fn complement_in_place(
	automaton: &mut Nfa,
	symbols: SymbolList,
	algorithm: Complementation,
) -> Status {
	try_report(|| {
		let options = algorithm.to_core()?;
		*automaton = mem::take(automaton).into_complement(&symbols, options);

		Ok(())
	})
}

fn interval_complement_in_place(
	automaton: &mut IntervalNfa,
	symbols: IntervalList,
	algorithm: Complementation,
) -> Status {
	try_report(|| {
		let symbols = symbols.intervals().map_err(invalid_symbols)?;
		let options = algorithm.to_core()?;
		*automaton = mem::take(automaton).into_complement(&symbols, options);

		Ok(())
	})
}
