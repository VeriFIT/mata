//! The classical subset construction (libmata's `algorithms::determinize_classical`, including its subset map,
//! discovery callback, and symbol restriction), and libmata's `mata::nfa::determinize` choosing between it and
//! the "Four Russians" construction, with or without a reduction of the result.

use std::fmt;
use std::str::FromStr;

use hashbrown::HashTable;

use super::structural::without_epsilon;
use crate::hash::hash_range;
use crate::ops::four_russians::{self, FourRussiansOptions};
use crate::sync_iter::SyncIter;
use crate::{Nfa, SparseSet, State, Symbol, SymbolPost};

type MacrostateDiscover<'a> = dyn FnMut(&Nfa, State, &[State]) -> bool + 'a;

/// libmata's `algorithms::DeterminizationReduction`: the reduction of the DFA of the subset construction to
/// a smaller DFA for the same language, not always minimal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeterminizationReduction {
	/// No reduction.
	#[default]
	None,
	/// Merge bisimilar states. Fast.
	Bisimulation,
	/// Also use the simulation. Smaller DFAs, but memory quadratic in the number of states.
	Simulation,
	/// Start with `Bisimulation`, and switch to `Simulation` if the DFA turns out large.
	Adaptive,
}

/// The algorithm of [`determinize`]: libmata's `"algorithm"` parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeterminizationAlgorithm {
	/// `"classical"`: [`determinize_classical_reduced`].
	Classical,
	/// `"four_russians"`, the default: [`four_russians::determinize_four_russians_with`].
	#[default]
	FourRussians,
}

/// A parameter value libmata's `determinize` does not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownParameterValue {
	/// The parameter: `"algorithm"` or `"reduction"`.
	pub key: &'static str,
	/// The unknown value.
	pub value: String,
}

impl fmt::Display for UnknownParameterValue {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(
			f,
			"determinize received an unknown value of the \"{}\" key: {}",
			self.key, self.value
		)
	}
}

impl std::error::Error for UnknownParameterValue {}

impl FromStr for DeterminizationReduction {
	type Err = UnknownParameterValue;

	/// libmata's values of the `"reduction"` parameter.
	fn from_str(value: &str) -> Result<Self, Self::Err> {
		match value {
			"none" => Ok(Self::None),
			"bisimulation" => Ok(Self::Bisimulation),
			"simulation" => Ok(Self::Simulation),
			"adaptive" => Ok(Self::Adaptive),
			_ => Err(UnknownParameterValue {
				key: "reduction",
				value: value.to_owned(),
			}),
		}
	}
}

impl FromStr for DeterminizationAlgorithm {
	type Err = UnknownParameterValue;

	/// libmata's values of the `"algorithm"` parameter.
	fn from_str(value: &str) -> Result<Self, Self::Err> {
		match value {
			"classical" => Ok(Self::Classical),
			"four_russians" => Ok(Self::FourRussians),
			_ => Err(UnknownParameterValue {
				key: "algorithm",
				value: value.to_owned(),
			}),
		}
	}
}

/// libmata's `mata::nfa::determinize(aut, nullptr, std::nullopt, nullptr, params)` with `params` holding
/// `algorithm` and `reduction`, numbered as libmata numbers it.
#[must_use]
pub fn determinize(
	aut: &Nfa,
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
) -> Nfa {
	match algorithm {
		DeterminizationAlgorithm::FourRussians => four_russians::determinize_four_russians_with(
			aut,
			&FourRussiansOptions {
				block_size: 0,
				reduction,
			},
		),
		DeterminizationAlgorithm::Classical => determinize_classical_reduced(aut, reduction),
	}
}

/// Determinizes `aut` as a language of words, treating [`crate::EPSILON`] as the empty word.
/// Returns `None` if the construction would exceed `max_states`.
#[must_use]
pub fn determinize_within(aut: &Nfa, max_states: usize) -> Option<Nfa> {
	if max_states == 0 {
		return None;
	}
	determinize_within_symbols(&without_epsilon(aut), max_states, None)
}

/// The bounded subset construction with epsilon semantics chosen by the caller.
pub(super) fn determinize_within_symbols(
	aut: &Nfa,
	max_states: usize,
	symbols: Option<&[Symbol]>,
) -> Option<Nfa> {
	let restricted = symbols.and_then(|symbols| without_other_symbols(aut, symbols));
	four_russians::determinize_bounded(restricted.as_ref().unwrap_or(aut), max_states)
}

/// [`determinize`] with a subset map in DFA state order. Reduced macrostates contain the original
/// state IDs of their surviving class representatives. `restrict_to_symbols`, if present, must
/// be sorted and unique.
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
#[must_use]
pub fn determinize_with_subset_map(
	aut: &Nfa,
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
	restrict_to_symbols: Option<&[Symbol]>,
) -> (Nfa, Vec<Vec<State>>) {
	if algorithm == DeterminizationAlgorithm::Classical
		&& reduction == DeterminizationReduction::None
	{
		let (result, subsets) =
			determinize_classical_impl::<true>(aut, |_| {}, usize::MAX, restrict_to_symbols, None);
		return (result.expect("no macrostate limit"), subsets);
	}
	let restricted = restrict_to_symbols.and_then(|symbols| without_other_symbols(aut, symbols));
	let input = restricted.as_ref().unwrap_or(aut);
	match (algorithm, reduction) {
		(DeterminizationAlgorithm::FourRussians, DeterminizationReduction::None) => {
			four_russians::determinize_four_russians_with_subset_map(input)
		}
		(DeterminizationAlgorithm::FourRussians, _) => {
			four_russians::determinize_reduced_four_russians::<true>(input, reduction, 0)
		}
		(DeterminizationAlgorithm::Classical, _) => {
			four_russians::determinize_reduced_classically::<true>(input, reduction)
		}
	}
}

/// [`determinize`] over only the sorted, unique `restrict_to_symbols` (libmata's `determinize` with its symbol
/// restriction). Other transitions do not create macrostates.
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
#[must_use]
pub fn determinize_restricted(
	aut: &Nfa,
	restrict_to_symbols: &[Symbol],
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
) -> Nfa {
	if algorithm == DeterminizationAlgorithm::Classical
		&& reduction == DeterminizationReduction::None
	{
		return determinize_classical_impl::<false>(
			aut,
			|_| {},
			usize::MAX,
			Some(restrict_to_symbols),
			None,
		)
		.0
		.expect("no macrostate limit");
	}
	if let Some(restricted) = without_other_symbols(aut, restrict_to_symbols) {
		return determinize(&restricted, algorithm, reduction);
	}
	determinize(aut, algorithm, reduction)
}

/// `aut` without transitions outside `symbols`, or `None` when no transition has to be removed.
fn without_other_symbols(aut: &Nfa, symbols: &[Symbol]) -> Option<Nfa> {
	if !aut
		.delta
		.posts()
		.iter()
		.flat_map(|post| post.iter())
		.any(|post| symbols.binary_search(&post.symbol).is_err())
	{
		return None;
	}
	let mut restricted = aut.clone();
	for post in restricted.delta.posts_mut() {
		post.retain(|post| symbols.binary_search(&post.symbol).is_ok());
	}
	Some(restricted)
}

/// libmata's `algorithms::determinize_classical(aut, nullptr, std::nullopt, nullptr, reduction)`.
#[must_use]
pub fn determinize_classical_reduced(aut: &Nfa, reduction: DeterminizationReduction) -> Nfa {
	if reduction == DeterminizationReduction::None {
		return determinize_classical(aut);
	}
	four_russians::determinize_reduced_classically::<false>(aut, reduction).0
}

fn intersects(final_: &SparseSet, states: &[State]) -> bool {
	states.iter().any(|&state| final_.contains(state))
}

/// Macrostates by result state, looked up through a table of (result state, hash).
///
/// libmata keys an `std::unordered_map<StateSet, State>` by the macrostates; here they live in one vector
/// and the table holds indices into it.
struct Macrostates {
	sets: Vec<Vec<State>>,
	table: HashTable<(State, u64)>,
}

impl Macrostates {
	fn new() -> Self {
		Macrostates {
			sets: Vec::new(),
			table: HashTable::new(),
		}
	}

	#[inline]
	fn find(&self, hash: u64, set: &[State]) -> Option<State> {
		self.table
			.find(hash, |&(id, h)| h == hash && self.sets[id as usize] == set)
			.map(|&(id, _)| id)
	}

	#[inline]
	fn insert(&mut self, hash: u64, id: State, set: Vec<State>) {
		debug_assert_eq!(id as usize, self.sets.len());
		self.sets.push(set);
		self.table.insert_unique(hash, (id, hash), |&(_, h)| h);
	}
}

/// The DFA of `aut` by the classical subset construction, numbered as libmata numbers it.
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
#[must_use]
pub fn determinize_classical(aut: &Nfa) -> Nfa {
	determinize_classical_pruned::<false>(aut, |_| {}, usize::MAX)
		.expect("no macrostate limit")
		.0
}

/// [`determinize_classical`] with the sorted NFA states of every DFA state, in DFA state order (libmata's
/// classical subset map).
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
#[must_use]
pub fn determinize_classical_with_subset_map(aut: &Nfa) -> (Nfa, Vec<Vec<State>>) {
	let (result, subsets) = determinize_classical_impl::<true>(aut, |_| {}, usize::MAX, None, None);
	(result.expect("no macrostate limit"), subsets)
}

/// [`determinize_classical`] with `discover` called for every new macrostate, after its incoming transition has
/// been added. Returning false stops with the DFA constructed so far. As in libmata, a transition-free input does
/// not trigger the callback.
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
pub fn determinize_classical_with_callback(
	aut: &Nfa,
	mut discover: impl FnMut(&Nfa, State, &[State]) -> bool,
) -> Nfa {
	determinize_classical_impl::<false>(aut, |_| {}, usize::MAX, None, Some(&mut discover))
		.0
		.expect("no macrostate limit")
}

/// Determinizes without reduction, returning both the partial DFA and its subsets in DFA state order.
/// `discover` runs after each new state's incoming edge is added and may stop construction by returning
/// false. If supplied, `restrict_to_symbols` is a sorted, unique list of symbols to keep.
///
/// # Panics
///
/// If the construction exhausts the addressable state space.
pub fn determinize_with_subset_map_and_callback(
	aut: &Nfa,
	algorithm: DeterminizationAlgorithm,
	restrict_to_symbols: Option<&[Symbol]>,
	mut discover: impl FnMut(&Nfa, State, &[State]) -> bool,
) -> (Nfa, Vec<Vec<State>>) {
	match algorithm {
		DeterminizationAlgorithm::Classical => {
			let (result, subsets) = determinize_classical_impl::<true>(
				aut,
				|_| {},
				usize::MAX,
				restrict_to_symbols,
				Some(&mut discover),
			);
			(result.expect("no macrostate limit"), subsets)
		}
		DeterminizationAlgorithm::FourRussians => {
			let restricted =
				restrict_to_symbols.and_then(|symbols| without_other_symbols(aut, symbols));
			let input = restricted.as_ref().unwrap_or(aut);
			let (result, subsets) =
				four_russians::determinize_with_callback_and_map(input, &mut discover);
			// A restriction removing every transition still discovers the initial subset.
			if restricted.is_some() && input.delta.is_empty() {
				discover(&result, 0, &subsets[0]);
			}
			(result, subsets)
		}
	}
}

/// libmata's `determinize_classical_with()`: the classical subset construction with every macrostate passed
/// through `prune` before its lookup, or nothing once it finds a DFA state numbered `max_macrostates` or more
/// (as libmata's discovery callback of `determinize_reduced_classically()` stops it).
pub(super) fn determinize_classical_pruned<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	prune: impl FnMut(&mut Vec<State>),
	max_macrostates: usize,
) -> Option<(Nfa, Vec<Vec<State>>)> {
	let (result, subsets) =
		determinize_classical_impl::<TRACK_SUBSETS>(aut, prune, max_macrostates, None, None);
	result.map(|dfa| (dfa, subsets))
}

fn determinize_classical_impl<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	mut prune: impl FnMut(&mut Vec<State>),
	max_macrostates: usize,
	restrict_to_symbols: Option<&[Symbol]>,
	mut discover: Option<&mut MacrostateDiscover<'_>>,
) -> (Option<Nfa>, Vec<Vec<State>>) {
	if aut.is_deterministic() {
		// A macrostate of one state has nothing to prune.
		return renumber_deterministic::<TRACK_SUBSETS>(
			aut,
			max_macrostates,
			restrict_to_symbols,
			discover,
		);
	}
	let mut result = Nfa::new();
	let mut macrostates = Macrostates::new();
	let mut worklist: Vec<State> = Vec::new();

	let initial_res = result.add_state();
	result.initial.insert(initial_res);
	let mut initial: Vec<State> = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	prune(&mut initial);
	if intersects(&aut.final_, &initial) {
		result.final_.insert(initial_res);
	}
	macrostates.insert(hash_range(&initial), initial_res, initial);
	worklist.push(initial_res);
	if aut.delta.is_empty() {
		let subsets = if TRACK_SUBSETS {
			std::mem::take(&mut macrostates.sets)
		} else {
			Vec::new()
		};
		return (Some(result), subsets);
	}
	if let Some(discover) = discover.as_deref_mut()
		&& !discover(
			&result,
			initial_res,
			&macrostates.sets[initial_res as usize],
		) {
		let subsets = if TRACK_SUBSETS {
			std::mem::take(&mut macrostates.sets)
		} else {
			Vec::new()
		};
		return (Some(result), subsets);
	}

	let mut iter = SyncIter::new();
	while let Some(state_res) = worklist.pop() {
		let states = &macrostates.sets[state_res as usize];
		if states.is_empty() {
			break;
		}
		iter.reset();
		for &state in states {
			iter.push(aut.delta.state_post(state));
		}
		while iter.advance() {
			let symbol = iter.symbol();
			if restrict_to_symbols.is_some_and(|symbols| symbols.binary_search(&symbol).is_err()) {
				continue;
			}
			let mut targets = iter.unify_targets();
			prune(&mut targets);
			let hash = hash_range(&targets);
			let mut inserted = false;
			let target_res = if let Some(found) = macrostates.find(hash, &targets) {
				found
			} else {
				let new = result.add_state();
				if new as usize >= max_macrostates {
					return (None, Vec::new());
				}
				if intersects(&aut.final_, &targets) {
					result.final_.insert(new);
				}
				macrostates.insert(hash, new, targets);
				worklist.push(new);
				inserted = true;
				new
			};
			result
				.delta
				.mutable_state_post(state_res)
				.push(SymbolPost::single(symbol, target_res));
			if inserted
				&& let Some(discover) = discover.as_deref_mut()
				&& !discover(&result, target_res, &macrostates.sets[target_res as usize])
			{
				let subsets = if TRACK_SUBSETS {
					std::mem::take(&mut macrostates.sets)
				} else {
					Vec::new()
				};
				return (Some(result), subsets);
			}
		}
	}
	let subsets = if TRACK_SUBSETS {
		macrostates.sets
	} else {
		Vec::new()
	};
	(Some(result), subsets)
}

/// The fast path of a DFA: renumbers its reachable states in the order the subset construction finds them.
fn renumber_deterministic<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	max_macrostates: usize,
	restrict_to_symbols: Option<&[Symbol]>,
	mut discover: Option<&mut MacrostateDiscover<'_>>,
) -> (Option<Nfa>, Vec<Vec<State>>) {
	const UNSEEN: State = State::MAX;
	let mut result = Nfa::new();
	let mut subsets = Vec::new();
	let initial_res = result.add_state();
	result.initial.insert(initial_res);
	let initial_orig = aut.initial.as_slice()[0];
	if aut.final_.contains(initial_orig) {
		result.final_.insert(initial_res);
	}
	if TRACK_SUBSETS {
		subsets.push(vec![initial_orig]);
	}
	if aut.delta.is_empty() {
		return (Some(result), subsets);
	}
	if let Some(discover) = discover.as_deref_mut()
		&& !discover(&result, initial_res, &[initial_orig])
	{
		return (Some(result), subsets);
	}
	let mut renaming = vec![UNSEEN; aut.num_states()];
	renaming[initial_orig as usize] = initial_res;
	let mut worklist = vec![initial_orig];
	while let Some(state_orig) = worklist.pop() {
		let state_res = renaming[state_orig as usize];
		for symbol_post in aut.delta.state_post(state_orig).iter() {
			let Some(&target_orig) = symbol_post.targets.first() else {
				continue;
			};
			if restrict_to_symbols
				.is_some_and(|symbols| symbols.binary_search(&symbol_post.symbol).is_err())
			{
				continue;
			}
			let mut target_res = renaming[target_orig as usize];
			let target_is_new = target_res == UNSEEN;
			if target_is_new {
				target_res = result.add_state();
				if target_res as usize >= max_macrostates {
					return (None, Vec::new());
				}
				renaming[target_orig as usize] = target_res;
				if aut.final_.contains(target_orig) {
					result.final_.insert(target_res);
				}
				if TRACK_SUBSETS {
					subsets.push(vec![target_orig]);
				}
				worklist.push(target_orig);
			}
			result
				.delta
				.mutable_state_post(state_res)
				.push(SymbolPost::single(symbol_post.symbol, target_res));
			if target_is_new
				&& let Some(discover) = discover.as_deref_mut()
				&& !discover(&result, target_res, &[target_orig])
			{
				return (Some(result), subsets);
			}
		}
	}
	(Some(result), subsets)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample_nfa() -> Nfa {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.initial.insert(1);
		aut.final_.insert(2);
		aut.add_transition(0, 1, 2);
		aut.add_transition(1, 1, 3);
		aut.add_transition(0, 2, 1);
		aut
	}

	#[test]
	fn bounded_determinization_counts_the_result_after_epsilon_removal() {
		use crate::EPSILON;

		assert!(determinize_within(&Nfa::new(), 0).is_none());
		assert!(determinize_within(&Nfa::new(), 1).unwrap().is_lang_empty());
		let mut aut = Nfa::from_word(&[EPSILON, 1, 2]);
		aut.add_transition(0, 1, 4);
		assert!(determinize_within(&aut, 2).is_none());
		let dfa = determinize_within(&aut, 3).unwrap();
		assert!(dfa.is_deterministic());
		assert!(dfa.is_in_lang(&[1, 2], false));
		assert!(!dfa.is_in_lang(&[EPSILON, 1, 2], false));
	}

	#[test]
	fn classical_subset_map_tracks_every_dfa_state() {
		let (dfa, subsets) = determinize_classical_with_subset_map(&sample_nfa());
		assert_eq!(subsets[dfa.initial.as_slice()[0] as usize], vec![0, 1]);
		assert_eq!(subsets.len(), dfa.num_states());
		for transition in dfa.delta.transitions() {
			let expected = &subsets[transition.target as usize];
			assert!(expected.iter().all(|&q| q < 4));
			assert!(expected.windows(2).all(|pair| pair[0] < pair[1]));
		}
		assert_eq!(subsets[1], vec![2, 3]);
	}

	#[test]
	fn classical_callback_sees_partial_dfa_and_stops() {
		let mut discoveries = Vec::new();
		let partial = determinize_classical_with_callback(&sample_nfa(), |dfa, state, subset| {
			discoveries.push((state, subset.to_vec(), dfa.delta.num_transitions()));
			discoveries.len() < 2
		});
		assert_eq!(discoveries, vec![(0, vec![0, 1], 0), (1, vec![2, 3], 1)]);
		assert_eq!(partial.num_states(), 2);
		assert!(partial.delta.contains(0, 1, 1));
		assert!(!partial.delta.contains(0, 2, 0));

		let mut called = false;
		let deterministic = Nfa::from_word(&[1]);
		let stopped = determinize_classical_with_callback(&deterministic, |_, _, _| {
			called = true;
			false
		});
		assert!(called);
		assert_eq!(stopped.num_states(), 1);
		assert!(stopped.delta.is_empty());

		called = false;
		let empty = Nfa::with_states(1);
		determinize_classical_with_callback(&empty, |_, _, _| {
			called = true;
			true
		});
		assert!(!called);
	}

	#[test]
	fn restricted_dispatch_ignores_foreign_transitions() {
		for algorithm in [
			DeterminizationAlgorithm::Classical,
			DeterminizationAlgorithm::FourRussians,
		] {
			let dfa = determinize_restricted(
				&sample_nfa(),
				&[1],
				algorithm,
				DeterminizationReduction::None,
			);
			assert_eq!(dfa.num_states(), 2);
			assert!(dfa.delta.contains(0, 1, 1));
			assert!(!dfa.delta.contains(0, 2, 0));
			assert_eq!(dfa.delta.num_transitions(), 1);
		}
	}

	#[test]
	fn subset_map_keeps_only_discovered_states_after_restriction() {
		let mut aut = Nfa::from_word(&[1, 2]);
		aut.add_transition(0, 3, 2);
		for algorithm in [
			DeterminizationAlgorithm::Classical,
			DeterminizationAlgorithm::FourRussians,
		] {
			let mut calls = Vec::new();
			let (result, subsets) = determinize_with_subset_map_and_callback(
				&aut,
				algorithm,
				Some(&[1]),
				|_, state, subset| {
					calls.push(subset.to_vec());
					state == 0
				},
			);
			assert_eq!(subsets, [vec![0], vec![1]]);
			assert_eq!(calls, subsets);
			assert_eq!(result.delta.num_transitions(), 1);
			assert!(result.delta.contains(0, 1, 1));
			let mut called = false;
			let (result, subsets) =
				determinize_with_subset_map_and_callback(&aut, algorithm, Some(&[]), |_, _, _| {
					called = true;
					false
				});
			assert!(called);
			assert_eq!(subsets, [vec![0]]);
			assert!(result.delta.is_empty());
		}
	}
}
