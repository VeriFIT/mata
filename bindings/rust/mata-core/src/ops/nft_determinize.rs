//! NFT determinization and minimization: libmata's `mata::nft::determinize`, `mata::nft::minimize` (default
//! parameters), `algorithms::minimize_brzozowski`, `mata::nft::revert` and `internal::from_flat_by_distance`.

use std::fmt;

use hashbrown::HashTable;

use crate::hash::{hash_mix, hash_range};
use crate::nft::InvalidLevels;
use crate::ops::minimize::{NondeterministicInput, minimize_hopcroft};
use crate::ops::{composite, structural};
use crate::sync_iter::{SyncIter, merge};
use crate::{DONT_CARE, JumpMode, Level, Levels, Nfa, Nft, SparseSet, State, Symbol, SymbolPost};

fn intersects(final_: &SparseSet, states: &[State]) -> bool {
	states.iter().any(|&state| final_.contains(state))
}

/// A pending jump of a result state: the symbol that reached it and the targets on later levels.
type WipJump = Option<(Symbol, Vec<State>)>;

/// The determinization of `nft` (libmata's `mata::nft::determinize`), numbered as libmata numbers it.
///
/// The targets of a symbol lying on several levels resolve only those on the nearest level; the others stay as a
/// pending jump of the new state over the same symbol. Such a state is shared only by the same targets reached
/// over the same symbol.
///
/// # Panics
///
/// When the levels miss a target state, or a symbol post has no targets (both undefined in libmata).
#[must_use]
pub fn determinize(nft: &Nft) -> Nft {
	determinize_impl::<false>(nft).0
}

/// Determinizes `nft` and returns the input subset of each result state. An empty entry denotes a state
/// that libmata's subset map does not report (a mixed-level state or the initial state of an empty delta).
///
/// # Panics
///
/// See [`determinize`].
#[must_use]
pub fn determinize_with_subset_map(nft: &Nft) -> (Nft, Vec<Vec<State>>) {
	determinize_impl::<true>(nft)
}

#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
fn determinize_impl<const MAP: bool>(nft: &Nft) -> (Nft, Vec<Vec<State>>) {
	let mut result = Nft::new(nft.levels.num_levels);
	if nft.aut.initial.is_empty() {
		return (result, Vec::new());
	}
	let levels = &nft.levels.levels;
	let delta = &nft.aut.delta;

	// The states each result state resolves; for a single-level state, also its key in `subset_map`.
	let mut resolved: Vec<Vec<State>> = Vec::new();
	let mut wip_jumps: Vec<WipJump> = Vec::new();
	// Result states with single-level target sets, keyed by `resolved`, with their hashes.
	let mut subset_map: HashTable<(State, u64)> = HashTable::new();
	// (targets, symbol, result state) of the states with targets on several levels.
	let mut mixed_keys: Vec<(Vec<State>, Symbol, State)> = Vec::new();
	let mut mixed_map: HashTable<(usize, u64)> = HashTable::new();

	let mut initial = nft.aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let initial_res = result.add_state();
	result.aut.initial.insert(initial_res);
	if intersects(&nft.aut.final_, &initial) {
		result.aut.final_.insert(initial_res);
	}
	if delta.is_empty() {
		return (result, if MAP { vec![Vec::new()] } else { Vec::new() });
	}
	let initial_hash = hash_range(&initial);
	resolved.push(initial);
	wip_jumps.push(None);
	subset_map.insert_unique(initial_hash, (initial_res, initial_hash), |&(_, hash)| hash);
	let mut worklist: Vec<State> = vec![initial_res];

	let mut iter = SyncIter::new();
	while let Some(source_res) = worklist.pop() {
		let sources = &resolved[source_res as usize];
		if sources.is_empty() {
			break;
		}
		iter.reset();
		for &source in sources {
			iter.push(delta.state_post(source));
		}
		let mut wip = wip_jumps[source_res as usize].take();
		let mut next = iter.advance().then(|| iter.symbol());
		while let Some((symbol, targets)) = next_targets(&mut iter, &mut next, &mut wip) {
			// The created target has the minimal level of the targets, level 0 last.
			let next_level = targets
				.iter()
				.map(|&state| levels[state as usize])
				.min_by_key(|&level| level.wrapping_sub(1))
				.expect("a symbol post with targets");
			let is_mixed = next_level != 0
				&& targets
					.iter()
					.any(|&state| levels[state as usize] != next_level);

			let target_res = if is_mixed {
				let hash = hash_mix(hash_range(&targets) ^ u64::from(symbol));
				if let Some(&(key, _)) = mixed_map.find(hash, |&(key, key_hash)| {
					key_hash == hash && mixed_keys[key].1 == symbol && mixed_keys[key].0 == targets
				}) {
					mixed_keys[key].2
				} else {
					let (targets_resolved, targets_partial): (Vec<State>, Vec<State>) = targets
						.iter()
						.partition(|&&state| levels[state as usize] == next_level);
					let new = result.add_state_with_level(next_level);
					mixed_map.insert_unique(hash, (mixed_keys.len(), hash), |&(_, hash)| hash);
					mixed_keys.push((targets, symbol, new));
					wip_jumps.push(Some((symbol, targets_partial)));
					resolved.push(targets_resolved);
					worklist.push(new);
					new
				}
			} else {
				let hash = hash_range(&targets);
				if let Some(&(found, _)) = subset_map.find(hash, |&(id, key_hash)| {
					key_hash == hash && resolved[id as usize] == targets
				}) {
					found
				} else {
					let new = result.add_state_with_level(next_level);
					subset_map.insert_unique(hash, (new, hash), |&(_, hash)| hash);
					// `Nft` transition cannot jump beyond level 0, so the targets resolve here.
					if next_level == 0 && intersects(&nft.aut.final_, &targets) {
						result.aut.final_.insert(new);
					}
					wip_jumps.push(None);
					resolved.push(targets);
					worklist.push(new);
					new
				}
			};
			result
				.aut
				.delta
				.mutable_state_post(source_res)
				.push(SymbolPost::single(symbol, target_res));
		}
	}
	if MAP {
		for (_, _, state) in mixed_keys {
			resolved[state as usize] = Vec::new();
		}
		(result, resolved)
	} else {
		(result, Vec::new())
	}
}

/// Merge the pending jump into the synchronized post stream without borrowing it into the reusable iterator.
fn next_targets(
	iter: &mut SyncIter<'_>,
	next: &mut Option<Symbol>,
	wip: &mut WipJump,
) -> Option<(Symbol, Vec<State>)> {
	let pending = wip.as_ref().map(|&(symbol, _)| symbol);
	let Some(symbol) = *next else {
		return wip.take();
	};
	if pending.is_some_and(|p| p < symbol) {
		return wip.take();
	}
	let mut targets = iter.unify_targets();
	if pending == Some(symbol)
		&& let Some((_, partial)) = wip.take()
	{
		targets = merge(&targets, &partial);
	}
	*next = iter.advance().then(|| iter.symbol());
	Some((symbol, targets))
}

/// The levels of the reversed transducer: a state on level `l` moves to level `(N - l) mod N` (libmata's
/// `revert_levels`).
fn revert_levels(forward: &Levels, num_states: usize) -> Levels {
	let num_levels = forward.num_levels;
	let mut mapped = vec![0; num_states];
	if num_levels != 0 {
		for (to, &level) in mapped.iter_mut().zip(&forward.levels) {
			*to = ((num_levels - level as usize) % num_levels) as Level;
		}
	}
	Levels {
		levels: mapped,
		num_levels,
	}
}

/// The reversed transducer (libmata's `mata::nft::revert`): transitions, initial and final states and the order of
/// the levels reversed.
#[must_use]
pub fn revert(aut: &Nft) -> Nft {
	let num_states = aut.num_states();
	Nft {
		aut: structural::revert(&aut.aut),
		levels: revert_levels(&aut.levels, num_states),
	}
}

/// libmata's `algorithms::minimize_brzozowski` for transducers: `determinize(revert(determinize(revert(aut))))`.
#[must_use]
pub fn minimize_brzozowski(aut: &Nft) -> Nft {
	determinize(&revert(&determinize(&revert(aut))))
}

/// The transducer of a trimmed flattened transducer `flat` with `num_levels` levels, each state on the level given
/// by its distance from an initial state modulo `num_levels` (libmata's `internal::from_flat_by_distance`).
///
/// # Panics
///
/// When `num_levels` is 0.
#[must_use]
pub fn from_flat_by_distance(flat: Nfa, num_levels: usize) -> Nft {
	let unset = num_levels as Level;
	let mut levels = vec![unset; flat.num_states()];
	let mut worklist: Vec<State> = Vec::new();
	for state in &flat.initial {
		levels[state as usize] = 0;
		worklist.push(state);
	}
	while let Some(source) = worklist.pop() {
		let next = ((levels[source as usize] as usize + 1) % num_levels) as Level;
		for symbol_post in flat.delta.state_post(source).iter() {
			for &target in &symbol_post.targets {
				if levels[target as usize] == unset {
					levels[target as usize] = next;
					worklist.push(target);
				}
				debug_assert_eq!(
					levels[target as usize], next,
					"state {target} reached on two levels"
				);
			}
		}
	}
	Nft {
		aut: flat,
		levels: Levels { levels, num_levels },
	}
}

/// libmata's `mata::nft::minimize` with the default parameters: the transducer unwound to one symbol per level
/// (`JumpMode::RepeatSymbol`, [`DONT_CARE`] kept), trimmed, minimized by `nfa::minimize` ("auto"), and laid back on
/// the levels by distance.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn minimize(aut: &Nft) -> Result<Nft, InvalidLevels> {
	let flat = trimmed_flat(aut, JumpMode::RepeatSymbol)?;
	Ok(from_flat_by_distance(
		composite::minimize_auto(&flat),
		aut.levels.num_levels,
	))
}

/// The algorithm selected by the `algorithm` parameter of libmata's `mata::nft::minimize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimizeAlgorithm {
	/// Hopcroft with determinization as needed.
	#[default]
	Auto,
	/// Two rounds of reversal and determinization.
	Brzozowski,
	/// Hopcroft on a deterministic input.
	Hopcroft,
	/// Hopcroft with determinization as needed.
	HopcroftNondet,
}

/// Failure to flatten or minimize an NFT.
#[derive(Debug)]
pub enum MinimizeError {
	/// Invalid transducer levels.
	InvalidLevels(InvalidLevels),
	/// The flattened, trimmed input is nondeterministic and Hopcroft was requested explicitly.
	Nondeterministic(NondeterministicInput),
}

impl fmt::Display for MinimizeError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::InvalidLevels(err) => err.fmt(f),
			Self::Nondeterministic(err) => err.fmt(f),
		}
	}
}

impl std::error::Error for MinimizeError {}

/// Minimizes the transducer read in `jump_mode` by the chosen algorithm (libmata's `mata::nft::minimize`).
///
/// # Errors
///
/// For invalid levels, or nondeterministic input to [`MinimizeAlgorithm::Hopcroft`] after flattening and trimming.
pub fn minimize_with(
	aut: &Nft,
	jump_mode: JumpMode,
	algorithm: MinimizeAlgorithm,
) -> Result<Nft, MinimizeError> {
	let flat = trimmed_flat(aut, jump_mode).map_err(MinimizeError::InvalidLevels)?;
	let minimized = match algorithm {
		MinimizeAlgorithm::Auto | MinimizeAlgorithm::HopcroftNondet => {
			composite::minimize_auto(&flat)
		}
		MinimizeAlgorithm::Brzozowski => composite::minimize_brzozowski(&flat),
		MinimizeAlgorithm::Hopcroft => {
			minimize_hopcroft(&flat).map_err(MinimizeError::Nondeterministic)?
		}
	};
	Ok(from_flat_by_distance(minimized, aut.levels.num_levels))
}

fn trimmed_flat(aut: &Nft, jump_mode: JumpMode) -> Result<Nfa, InvalidLevels> {
	let mut flat = aut.to_nfa_update_copy(&[DONT_CARE], jump_mode)?;
	flat.trim();
	Ok(flat)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mixed_targets_remember_the_symbol_that_reached_them() {
		let mut nft = Nft::with_states(4, 2);
		nft.levels.set(1, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(2);
		for symbol in [4, 5] {
			nft.aut.delta.add(0, symbol, 1);
			nft.aut.delta.add(0, symbol, 2);
		}
		nft.aut.delta.add(1, 5, 3);

		let (result, subsets) = determinize_with_subset_map(&nft);
		assert_eq!(
			subsets,
			[vec![0], vec![], vec![], vec![2, 3], vec![2], vec![3]]
		);
		assert!(result.aut.is_identical(&determinize(&nft).aut));
		let delta = &result.aut.delta;
		assert_eq!(result.levels.levels, [0, 1, 1, 0, 0, 0]);
		assert!(delta.contains(0, 4, 1));
		assert!(delta.contains(0, 5, 2));
		assert!(delta.contains(2, 5, 3));
		assert!(!delta.contains(2, 4, 4));
		assert!(delta.contains(1, 4, 4));
		assert!(delta.contains(1, 5, 5));
		assert!(result.aut.final_.contains(3) && result.aut.final_.contains(4));
		assert!(!result.aut.final_.contains(5));
	}

	#[test]
	fn minimize_algorithms_read_append_dont_cares() {
		let mut nft = Nft::with_states(2, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.add_transition(0, 7, 1);
		for algorithm in [
			MinimizeAlgorithm::Auto,
			MinimizeAlgorithm::Brzozowski,
			MinimizeAlgorithm::Hopcroft,
			MinimizeAlgorithm::HopcroftNondet,
		] {
			let minimized = minimize_with(&nft, JumpMode::AppendDontCares, algorithm).unwrap();
			assert_eq!(minimized.num_states(), 3);
			assert!(
				crate::ops::nft_word::is_in_lang(
					&minimized,
					&[vec![7], vec![8]],
					JumpMode::RepeatSymbol,
				)
				.unwrap()
			);
		}
		nft.aut.add_transition(0, 7, 2);
		nft.levels.set(2, 0);
		nft.aut.final_.insert(2);
		assert!(matches!(
			minimize_with(&nft, JumpMode::RepeatSymbol, MinimizeAlgorithm::Hopcroft),
			Err(MinimizeError::Nondeterministic(_))
		));
	}
}
