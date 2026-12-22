//! Native classical and partitioned Four-Russians determinization.

use std::collections::HashMap;

use crate::nfaintv::{AlphabetPartition, Interval, NfaIntv};
use crate::ops::determinize::{self, DeterminizationAlgorithm, DeterminizationReduction};
use crate::ops::four_russians::{self, FourRussiansOptions};
use crate::{Nfa, SmallStateSet, State};

/// Restricts an ascending sequence of interval pieces, preserving their order.
fn clip_part(
	piece: Interval,
	alphabet: Option<&[Interval]>,
	next: &mut usize,
	mut emit: impl FnMut(Interval) -> bool,
) -> bool {
	let Some(alphabet) = alphabet else {
		return emit(piece);
	};
	while *next < alphabet.len() && alphabet[*next].hi < piece.lo {
		*next += 1;
	}
	for interval in &alphabet[*next..] {
		if interval.lo > piece.hi {
			break;
		}
		if !emit(Interval::new(
			piece.lo.max(interval.lo),
			piece.hi.min(interval.hi),
		)) {
			return false;
		}
	}
	true
}

/// The intervals on which a macrostate's targets are constant, with those targets.
fn macrostate_pieces(
	aut: &NfaIntv,
	states: &[State],
	mut visit: impl FnMut(Interval, &[State]) -> bool,
) -> bool {
	let mut cuts = Vec::new();
	for &state in states {
		for entry in &aut.delta[state] {
			cuts.push(entry.interval.lo);
			if let Some(hi) = entry.interval.hi.checked_add(1) {
				cuts.push(hi);
			}
		}
	}
	cuts.sort_unstable();
	cuts.dedup();
	let posts: Vec<_> = states.iter().map(|&state| &aut.delta[state]).collect();
	let mut positions = vec![0; posts.len()];
	let mut targets = SmallStateSet::new();
	for (index, &lo) in cuts.iter().enumerate() {
		let hi = cuts.get(index + 1).map_or(crate::EPSILON, |&next| next - 1);
		targets.clear();
		for (post, position) in posts.iter().zip(&mut positions) {
			let entries = post.entries();
			while *position < entries.len() && entries[*position].interval.hi < lo {
				*position += 1;
			}
			if *position < entries.len() && entries[*position].interval.lo <= lo {
				for &target in &entries[*position].targets {
					targets.insert(target);
				}
			}
		}
		if !targets.is_empty() && !visit(Interval::new(lo, hi), &targets) {
			return false;
		}
	}
	true
}

type Discover<'a> = &'a mut dyn FnMut(&NfaIntv, State, &[State]) -> bool;

fn classical_deterministic(
	aut: &NfaIntv,
	alphabet: Option<&[Interval]>,
	mut discover: Option<Discover<'_>>,
) -> (NfaIntv, Vec<Vec<State>>) {
	let has_transitions = !aut.delta.is_empty();
	let mut result = NfaIntv::new();
	let initial = result.add_state();
	result.initial.insert(initial);
	let original = aut.initial.as_slice()[0];
	let mut renaming = vec![State::MAX; aut.num_states()];
	renaming[original as usize] = initial;
	let mut subsets = vec![Vec::new(); aut.num_states()];
	subsets[original as usize].push(original);
	if aut.final_.contains(original) {
		result.final_.insert(initial);
	}
	if !has_transitions {
		return (result, vec![vec![original]]);
	}
	if discover
		.as_mut()
		.is_some_and(|callback| !callback(&result, initial, &[original]))
	{
		return (result, vec![vec![original]]);
	}
	let mut worklist = vec![original];
	while let Some(original) = worklist.pop() {
		let state = renaming[original as usize];
		let mut next_alphabet = 0;
		for entry in &aut.delta[original] {
			let target_original = entry.targets[0];
			let go_on = clip_part(entry.interval, alphabet, &mut next_alphabet, |part| {
				let fresh = renaming[target_original as usize] == State::MAX;
				if fresh {
					let target = result.add_state();
					renaming[target_original as usize] = target;
					subsets[target_original as usize].push(target_original);
					if aut.final_.contains(target_original) {
						result.final_.insert(target);
					}
					worklist.push(target_original);
				}
				result.delta.mutable_post(state).append(
					part,
					SmallStateSet::single(renaming[target_original as usize]),
				);
				!fresh
					|| discover.as_mut().is_none_or(|callback| {
						callback(
							&result,
							renaming[target_original as usize],
							&[target_original],
						)
					})
			});
			if !go_on {
				let map = renaming
					.into_iter()
					.enumerate()
					.filter(|(_, state)| *state != State::MAX)
					.map(|(original, state)| (state, vec![original as State]))
					.collect::<HashMap<_, _>>();
				let mut ordered = vec![Vec::new(); result.num_states()];
				for (state, subset) in map {
					ordered[state as usize] = subset;
				}
				return (result, ordered);
			}
		}
	}
	let mut ordered = vec![Vec::new(); result.num_states()];
	for (original, state) in renaming.into_iter().enumerate() {
		if state != State::MAX {
			ordered[state as usize].clone_from(&subsets[original]);
		}
	}
	(result, ordered)
}

fn classical(
	aut: &NfaIntv,
	restriction: Option<&[Interval]>,
	mut discover: Option<Discover<'_>>,
) -> (NfaIntv, Vec<Vec<State>>) {
	let normalized = restriction.map(|intervals| super::normalize_intervals(intervals.to_vec()));
	let alphabet = normalized.as_deref();
	if aut.is_deterministic() {
		return classical_deterministic(aut, alphabet, discover);
	}
	let has_transitions = !aut.delta.is_empty();
	let mut result = NfaIntv::new();
	let initial = result.add_state();
	result.initial.insert(initial);
	let mut initial_states: Vec<_> = aut.initial.iter().collect();
	initial_states.sort_unstable();
	let mut lookup = HashMap::<Vec<State>, State>::new();
	let mut subsets = vec![initial_states.clone()];
	lookup.insert(initial_states.clone(), initial);
	if initial_states.iter().any(|&q| aut.final_.contains(q)) {
		result.final_.insert(initial);
	}
	if !has_transitions {
		return (result, subsets);
	}
	if discover
		.as_mut()
		.is_some_and(|callback| !callback(&result, initial, &initial_states))
	{
		return (result, subsets);
	}
	let mut worklist = vec![initial];
	while let Some(state) = worklist.pop() {
		let states = subsets[state as usize].clone();
		let mut next_alphabet = 0;
		let go_on = macrostate_pieces(aut, &states, |piece, targets| {
			let mut target_state = None;
			let mut inserted = false;
			clip_part(piece, alphabet, &mut next_alphabet, |part| {
				let target = *target_state.get_or_insert_with(|| {
					if let Some(&target) = lookup.get(targets) {
						return target;
					}
					let target = result.add_state();
					inserted = true;
					lookup.insert(targets.to_vec(), target);
					subsets.push(targets.to_vec());
					if targets.iter().any(|&q| aut.final_.contains(q)) {
						result.final_.insert(target);
					}
					worklist.push(target);
					target
				});
				result
					.delta
					.mutable_post(state)
					.append(part, SmallStateSet::single(target));
				!inserted
					|| discover
						.as_mut()
						.is_none_or(|callback| callback(&result, target, &subsets[target as usize]))
			})
		});
		if !go_on {
			return (result, subsets);
		}
	}
	(result, subsets)
}

/// The classical subset construction on intervals, with the callback invoked after each new state's
/// first incoming transition. The callback may stop the construction with a partial DFA.
#[must_use]
pub fn determinize_classical_with_callback(
	aut: &NfaIntv,
	restrict_to_symbols: Option<&[Interval]>,
	discover: impl FnMut(&NfaIntv, State, &[State]) -> bool,
) -> NfaIntv {
	let mut discover = discover;
	classical(aut, restrict_to_symbols, Some(&mut discover)).0
}

/// The classical subset construction over native interval pieces.
#[must_use]
pub fn determinize_classical(aut: &NfaIntv) -> NfaIntv {
	classical(aut, None, None).0
}

/// Classical determinization with each result state's source subset, optionally restricting labels.
#[must_use]
pub fn determinize_classical_with_subset_map(
	aut: &NfaIntv,
	restrict_to_symbols: Option<&[Interval]>,
) -> (NfaIntv, Vec<Vec<State>>) {
	classical(aut, restrict_to_symbols, None)
}

/// The selected determinization; reduced DFAs go through the elementary interval partition.
#[must_use]
pub fn determinize(
	aut: &NfaIntv,
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
) -> NfaIntv {
	if reduction == DeterminizationReduction::None
		&& (aut.is_deterministic() || algorithm == DeterminizationAlgorithm::Classical)
	{
		return classical(aut, None, None).0;
	}
	let partition = AlphabetPartition::new(&[aut], &[]);
	partition.from_nfa(&determinize::determinize(
		&partition.to_nfa(aut),
		algorithm,
		reduction,
	))
}

/// Selected determinization with source subsets and an optional alphabet restriction.
#[must_use]
pub fn determinize_with_subset_map(
	aut: &NfaIntv,
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
	restrict_to_symbols: Option<&[Interval]>,
) -> (NfaIntv, Vec<Vec<State>>) {
	if reduction == DeterminizationReduction::None
		&& (aut.is_deterministic() || algorithm == DeterminizationAlgorithm::Classical)
	{
		return classical(aut, restrict_to_symbols, None);
	}
	let partition = AlphabetPartition::new(&[aut], restrict_to_symbols.unwrap_or(&[]));
	let restriction = restrict_to_symbols.map(|i| partition.to_symbols(i));
	let (dfa, subsets) = determinize::determinize_with_subset_map(
		&partition.to_nfa(aut),
		algorithm,
		reduction,
		restriction.as_deref(),
	);
	(partition.from_nfa(&dfa), subsets)
}

/// Selected determinization over only the normalized `restrict_to_symbols`, without a subset map.
#[must_use]
pub fn determinize_restricted(
	aut: &NfaIntv,
	restrict_to_symbols: &[Interval],
	algorithm: DeterminizationAlgorithm,
	reduction: DeterminizationReduction,
) -> NfaIntv {
	if reduction == DeterminizationReduction::None
		&& (aut.is_deterministic() || algorithm == DeterminizationAlgorithm::Classical)
	{
		return classical(aut, Some(restrict_to_symbols), None).0;
	}
	let partition = AlphabetPartition::new(&[aut], restrict_to_symbols);
	partition.from_nfa(&determinize::determinize_restricted(
		&partition.to_nfa(aut),
		&partition.to_symbols(restrict_to_symbols),
		algorithm,
		reduction,
	))
}

/// Four-Russians determinization with explicit options.
#[must_use]
pub fn determinize_four_russians_with(aut: &NfaIntv, options: &FourRussiansOptions) -> NfaIntv {
	if aut.is_deterministic()
		&& options.block_size == 0
		&& options.reduction == DeterminizationReduction::None
	{
		return classical(aut, None, None).0;
	}
	let partition = AlphabetPartition::new(&[aut], &[]);
	partition.from_nfa(&four_russians::determinize_four_russians_with(
		&partition.to_nfa(aut),
		options,
	))
}

/// Four-Russians determinization with default options.
#[must_use]
pub fn determinize_four_russians(aut: &NfaIntv) -> NfaIntv {
	determinize_four_russians_with(aut, &FourRussiansOptions::default())
}

/// Returns `aut` unchanged when deterministic, or its determinization otherwise.
#[must_use]
pub fn as_dfa(aut: &NfaIntv) -> NfaIntv {
	if aut.is_deterministic() {
		aut.clone()
	} else {
		determinize_four_russians(aut)
	}
}

/// Determinization treating epsilon as the empty word; `None` if the DFA exceeds `max_states`.
#[must_use]
pub fn determinize_within(aut: &NfaIntv, max_states: usize) -> Option<NfaIntv> {
	if max_states == 0 {
		return None;
	}
	let input = super::remove_epsilon(aut, crate::EPSILON);
	let partition = AlphabetPartition::new(&[&input], &[]);
	determinize::determinize_within(&partition.to_nfa(&input), max_states)
		.map(|nfa: Nfa| partition.from_nfa(&nfa))
}

/// Restricts transitions to the normalized alphabet, splitting entries at its boundaries.
pub(super) fn restrict_to(aut: &mut NfaIntv, alphabet: &[Interval]) {
	for post in aut.delta.posts_mut() {
		let mut next = 0;
		let mut restricted = crate::nfaintv::IntervalPost::new();
		let mut clipped = false;
		for entry in &*post {
			let mut kept = 0;
			while next < alphabet.len() && alphabet[next].hi < entry.interval.lo {
				next += 1;
			}
			for interval in &alphabet[next..] {
				if interval.lo > entry.interval.hi {
					break;
				}
				restricted.append(
					Interval::new(
						entry.interval.lo.max(interval.lo),
						entry.interval.hi.min(interval.hi),
					),
					entry.targets.clone(),
				);
				kept += 1;
			}
			clipped |= kept != 1
				|| restricted
					.last()
					.is_some_and(|part| part.interval != entry.interval);
		}
		if clipped {
			*post = restricted;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn restricted_determinization_matches_subset_map_variant() {
		let mut aut = NfaIntv::with_states(4);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.add_transition(0, Interval::new(1, 9), 1);
		aut.add_transition(0, Interval::new(4, 12), 2);
		aut.add_transition(1, Interval::new(0, 5), 3);
		aut.add_transition(2, Interval::new(3, 20), 3);
		aut.add_transition(2, Interval::singleton(30), 0);
		let alphabet = [Interval::new(2, 6), Interval::new(10, 30)];
		for algorithm in [
			DeterminizationAlgorithm::FourRussians,
			DeterminizationAlgorithm::Classical,
		] {
			for reduction in [
				DeterminizationReduction::None,
				DeterminizationReduction::Bisimulation,
				DeterminizationReduction::Simulation,
			] {
				let restricted = determinize_restricted(&aut, &alphabet, algorithm, reduction);
				let (mapped, _) =
					determinize_with_subset_map(&aut, algorithm, reduction, Some(&alphabet));
				assert_eq!(restricted.print_to_mata(), mapped.print_to_mata());
				assert!(restricted.is_deterministic());
				assert!(restricted.is_in_lang(&[4, 5], false));
				assert!(!restricted.is_in_lang(&[1, 0], false));
			}
		}
	}
}
