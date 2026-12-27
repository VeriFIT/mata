//! NFT builders: libmata's `mata::nft::builder::create_empty_string_nft`, `from_nfa_with_levels_zero` and
//! `from_nfa_with_levels_advancing` (`src/nft/builder.cc`).

use crate::nft::{DEFAULT_LEVEL, InvalidLevels};
use crate::{
	DONT_CARE, EPSILON, JumpMode, Level, Levels, Nfa, Nft, SmallStateSet, State, Symbol, SymbolPost,
};

/// The transducer of the empty word on every tape: one initial and final state on level 0 (libmata's
/// `builder::create_empty_string_nft`).
#[must_use]
pub fn create_empty_string_nft(num_levels: usize) -> Nft {
	let mut aut = Nfa::with_states(1);
	aut.initial.insert(0);
	aut.final_.insert(0);
	Nft {
		aut,
		levels: Levels {
			levels: vec![DEFAULT_LEVEL],
			num_levels,
		},
	}
}

/// The one-level transducer of exactly `word` (libmata's `builder::create_single_word_nft`).
#[must_use]
pub fn create_single_word_nft(word: &[Symbol]) -> Nft {
	Nft::from_nfa(Nfa::from_word(word), 1, DEFAULT_LEVEL)
}

/// The transducer accepting every tuple, represented by one whole-round `DONT_CARE` jump
/// (libmata's `builder::create_sigma_star_nft(num_levels)`).
#[must_use]
pub fn create_sigma_star_nft(num_levels: usize) -> Nft {
	let mut nft = create_empty_string_nft(num_levels);
	nft.aut.add_transition(0, DONT_CARE, 0);
	nft
}

/// The identity transducer over the sorted, unique `symbols`, with no jumps (libmata's
/// `builder::create_sigma_star_nft(alphabet, num_levels)`).
#[must_use]
pub fn create_sigma_star_nft_with_symbols(symbols: &[Symbol], num_levels: usize) -> Nft {
	let mut nft = create_empty_string_nft(num_levels);
	for &symbol in symbols {
		nft.insert_identity(0, symbol, JumpMode::NoJump);
	}
	nft
}

/// The transducer of `nfa` whose states all stay on level 0: every transition `p -a-> q` becomes `p -a-> r` to a
/// new state `r` on level 1 per symbol post, then `r` reads `next_levels_symbol` (`a` if `None`) to `q`, through new
/// states on levels 2, …, `num_levels - 1` if `explicit_transitions`, else by one jump (libmata's
/// `builder::from_nfa_with_levels_zero`).
///
/// With one level, or neither `explicit_transitions` nor `next_levels_symbol`, `nfa` is only put on level 0.
/// [`EPSILON`] transitions stay as they are unless `next_levels_symbol` is another symbol.
///
/// # Panics
///
/// When `num_levels` is 0.
#[must_use]
pub fn from_nfa_with_levels_zero(
	nfa: &Nfa,
	num_levels: usize,
	explicit_transitions: bool,
	next_levels_symbol: Option<Symbol>,
) -> Nft {
	if num_levels == 1 || (!explicit_transitions && next_levels_symbol.is_none()) {
		return Nft::from_nfa(nfa.clone(), num_levels, DEFAULT_LEVEL);
	}

	let num_states = nfa.num_states();
	let mut nft = Nft::with_states(num_states, num_levels);
	nft.aut.initial = nfa.initial.clone();
	nft.aut.final_ = nfa.final_.clone();
	let keeps_epsilon = next_levels_symbol.is_none_or(|symbol| symbol == EPSILON);
	// Every post is built in ascending symbol and target order, so it is appended to, as libmata's insertions
	//  would leave it.
	for source in 0..num_states as State {
		for symbol_post in nfa.delta.state_post(source).iter() {
			let symbol = symbol_post.symbol;
			if symbol == EPSILON && keeps_epsilon {
				nft.aut
					.delta
					.mutable_state_post(source)
					.push(symbol_post.clone());
				continue;
			}
			// One level-1 state per symbol post, shared by its targets.
			let first_level_state = nft.add_state_with_level(1);
			if symbol_post.targets.is_empty() {
				continue;
			}
			let inner_symbol = next_levels_symbol.unwrap_or(symbol);
			nft.aut
				.delta
				.mutable_state_post(source)
				.push(SymbolPost::single(symbol, first_level_state));
			let first_level_targets = if explicit_transitions && num_levels > 2 {
				let mut chain_heads = SmallStateSet::new();
				for &target in &symbol_post.targets {
					let mut inner_source = nft.add_state_with_level(2);
					chain_heads.push_back(inner_source);
					for level in 3..num_levels as Level {
						let inner_target = nft.add_state_with_level(level);
						nft.aut
							.delta
							.mutable_state_post(inner_source)
							.push(SymbolPost::single(inner_symbol, inner_target));
						inner_source = inner_target;
					}
					nft.aut
						.delta
						.mutable_state_post(inner_source)
						.push(SymbolPost::single(inner_symbol, target));
				}
				chain_heads
			} else {
				symbol_post.targets.clone()
			};
			nft.aut
				.delta
				.mutable_state_post(first_level_state)
				.push(SymbolPost {
					symbol: inner_symbol,
					targets: first_level_targets,
				});
		}
	}
	nft
}

/// The transducer of `nfa` with `num_levels` levels, each state on the level of its distance from an initial state
/// modulo `num_levels`; the states no initial state reaches on level 0 (libmata's
/// `builder::from_nfa_with_levels_advancing`).
///
/// # Errors
///
/// When a state is reached on two levels, or a final state on another level than 0.
pub fn from_nfa_with_levels_advancing(nfa: Nfa, num_levels: usize) -> Result<Nft, InvalidLevels> {
	let unset = num_levels as Level;
	let mut levels = vec![unset; nfa.num_states()];
	let mut worklist: Vec<State> = Vec::with_capacity(nfa.initial.len());
	for state in &nfa.initial {
		levels[state as usize] = 0;
		worklist.push(state);
	}
	while let Some(source) = worklist.pop() {
		let mut next_level = levels[source as usize] + 1;
		if next_level == unset {
			next_level = 0;
		}
		for symbol_post in nfa.delta.state_post(source).iter() {
			for &target in &symbol_post.targets {
				let level = &mut levels[target as usize];
				if *level == unset {
					if next_level != 0 && nfa.final_.contains(target) {
						return Err(InvalidLevels(
							"Creating Nft from Nfa that does not represent a valid Nft (final state is not at level \
							 0) in mata::nft::Nft::from_nfa_with_levels_advancing()"
								.to_owned(),
						));
					}
					*level = next_level;
					worklist.push(target);
				} else if *level != next_level {
					return Err(InvalidLevels(
						"Creating Nft from Nfa that does not represent a valid Nft (a state has more possible \
						 levels) in mata::nft::Nft::from_nfa_with_levels_advancing()"
							.to_owned(),
					));
				}
			}
		}
	}
	for level in &mut levels {
		if *level == unset {
			*level = DEFAULT_LEVEL;
		}
	}
	Ok(Nft {
		aut: nfa,
		levels: Levels { levels, num_levels },
	})
}

#[cfg(test)]
mod tests {
	use super::{
		create_empty_string_nft, create_sigma_star_nft, create_sigma_star_nft_with_symbols,
		create_single_word_nft, from_nfa_with_levels_advancing, from_nfa_with_levels_zero,
	};
	use crate::{DONT_CARE, EPSILON, Nfa};

	fn nfa() -> Nfa {
		let mut nfa = Nfa::with_states(3);
		nfa.initial.insert(0);
		nfa.final_.insert(2);
		nfa.add_transition(0, 1, 1);
		nfa.add_transition(0, 1, 2);
		nfa.add_transition(1, EPSILON, 2);
		nfa
	}

	#[test]
	fn empty_string_keeps_the_levels() {
		let nft = create_empty_string_nft(3);
		assert_eq!(nft.levels.num_levels, 3);
		assert_eq!(nft.levels.levels, [0]);
		assert!(nft.aut.initial.contains(0) && nft.aut.final_.contains(0));
	}

	#[test]
	fn predefined_builders_have_the_reference_shape() {
		let word = create_single_word_nft(&[7, EPSILON, 42]);
		assert_eq!(word.levels.num_levels, 1);
		assert_eq!(word.aut.delta.num_transitions(), 3);
		assert!(word.aut.initial.contains(0) && word.aut.final_.contains(3));

		let any = create_sigma_star_nft(3);
		assert_eq!(any.levels.num_levels, 3);
		assert!(any.aut.delta.contains(0, DONT_CARE, 0));
		assert_eq!(any.aut.delta.num_transitions(), 1);

		let identity = create_sigma_star_nft_with_symbols(&[1, 2, 7], 2);
		assert_eq!(identity.num_states(), 4);
		assert_eq!(identity.aut.delta.num_transitions(), 6);
		for symbol in [1, 2, 7] {
			assert!(identity.aut.delta.transitions().any(|transition| {
				transition.source == 0 && transition.symbol == symbol && transition.target != 0
			}));
		}
		assert!(
			create_sigma_star_nft_with_symbols(&[], 2)
				.aut
				.delta
				.is_empty()
		);
	}

	#[test]
	fn explicit_transitions_spell_every_level() {
		let nft = from_nfa_with_levels_zero(&nfa(), 3, true, None);
		// One level-1 state for the post over 1, then a level-2 state per target.
		assert_eq!(nft.levels.levels, [0, 0, 0, 1, 2, 2]);
		let delta = &nft.aut.delta;
		assert!(delta.contains(0, 1, 3));
		assert!(delta.contains(3, 1, 4) && delta.contains(4, 1, 1));
		assert!(delta.contains(3, 1, 5) && delta.contains(5, 1, 2));
		assert!(delta.contains(1, EPSILON, 2));
		assert_eq!(delta.num_transitions(), 6);
	}

	#[test]
	fn next_levels_symbol_jumps_and_replaces_epsilon() {
		let nft = from_nfa_with_levels_zero(&nfa(), 3, false, Some(DONT_CARE));
		assert_eq!(nft.levels.levels, [0, 0, 0, 1, 1]);
		let delta = &nft.aut.delta;
		assert!(delta.contains(0, 1, 3) && delta.contains(3, DONT_CARE, 1));
		assert!(delta.contains(3, DONT_CARE, 2));
		assert!(delta.contains(1, EPSILON, 4) && delta.contains(4, DONT_CARE, 2));
		assert!(nft.validate_levels("test").is_ok());
	}

	#[test]
	fn one_level_keeps_the_automaton() {
		let nft = from_nfa_with_levels_zero(&nfa(), 1, true, Some(7));
		assert!(nft.aut.is_identical(&nfa()));
		assert_eq!(nft.levels.levels, [0, 0, 0]);
	}

	#[test]
	fn advancing_levels_follow_the_distance() {
		let mut nfa = Nfa::with_states(4);
		nfa.initial.insert(0);
		nfa.final_.insert(2);
		nfa.add_transition(0, 1, 1);
		nfa.add_transition(1, 2, 2);
		nfa.add_transition(2, 3, 1);
		let nft = from_nfa_with_levels_advancing(nfa.clone(), 2).expect("consistent levels");
		// State 3 is unreachable: level 0.
		assert_eq!(nft.levels.levels, [0, 1, 0, 0]);

		assert!(from_nfa_with_levels_advancing(nfa.clone(), 3).is_err());
		nfa.final_.insert(1);
		assert!(from_nfa_with_levels_advancing(nfa, 2).is_err());
	}
}
