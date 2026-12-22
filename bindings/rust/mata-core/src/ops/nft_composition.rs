//! General NFT composition by its reference pipeline (libmata's `CompositionSchedule` and
//! `compose_general_reference` in `src/nft/composition.cc`).

use std::fmt;

use crate::nft::{InvalidLevels, JumpMode, Level};
use crate::ops::nft_projection::ProjectsAllLevels;
use crate::{DONT_CARE, EPSILON, Nft, State};

use super::{nft_levels, nft_product, nft_projection, nft_reduce};

/// How composition normalizes its result (libmata's `CompositionNormalization`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompositionNormalization {
	/// Return the constructed result (trimmed by projection).
	None,
	/// Rewrite generated states only; the reference pipeline generates none of its own.
	GeneratedOnly,
	/// Remove epsilon where permitted, trim, and reduce by simulation.
	Full,
	/// The default: leave the reference result as constructed.
	#[default]
	Auto,
	/// Trim, including when synchronization levels are kept.
	Trim,
}

/// An invalid general-composition request or operand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidComposition(pub String);

impl fmt::Display for InvalidComposition {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for InvalidComposition {}

impl From<InvalidLevels> for InvalidComposition {
	fn from(error: InvalidLevels) -> Self {
		Self(error.0)
	}
}

impl From<ProjectsAllLevels> for InvalidComposition {
	fn from(error: ProjectsAllLevels) -> Self {
		Self(error.to_string())
	}
}

/// Which operand reads an aligned level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
	/// Only the LHS reads this aligned level.
	Lhs,
	/// Only the RHS reads this aligned level.
	Rhs,
	/// Both operands synchronize on this aligned level.
	Sync,
}

/// An aligned level of a [`CompositionSchedule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
	/// Which operand reads this aligned level.
	pub owner: Owner,
	/// The level the LHS reads here, or its next level when only the RHS reads (0 after its last level).
	pub lhs_level: Level,
	/// The level the RHS reads here, or its next level when only the LHS reads (0 after its last level).
	pub rhs_level: Level,
}

/// The common level layout of general composition (libmata's `CompositionSchedule`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompositionSchedule {
	/// The aligned levels in result order.
	pub positions: Vec<Position>,
}

impl CompositionSchedule {
	/// Lays out two operands on their strictly increasing, in-range synchronization levels.
	///
	/// # Panics
	///
	/// When the synchronization vectors have different lengths, or their levels are invalid for this layout.
	#[must_use]
	pub fn new(
		lhs_num_levels: usize,
		rhs_num_levels: usize,
		lhs_sync_levels: &[Level],
		rhs_sync_levels: &[Level],
	) -> Self {
		assert_eq!(lhs_sync_levels.len(), rhs_sync_levels.len());
		let mut positions =
			Vec::with_capacity(lhs_num_levels + rhs_num_levels - lhs_sync_levels.len());
		let mut lhs_level = 0;
		let mut rhs_level = 0;
		let append_one_sided_levels = |positions: &mut Vec<Position>,
		                               lhs_level: &mut Level,
		                               rhs_level: &mut Level,
		                               lhs_end: usize,
		                               rhs_end: usize| {
			// Once an operand has read its last level, its state is a zero-level state again.
			let waiting_rhs_level = if *rhs_level as usize == rhs_num_levels {
				0
			} else {
				*rhs_level
			};
			while (*lhs_level as usize) < lhs_end {
				positions.push(Position {
					owner: Owner::Lhs,
					lhs_level: *lhs_level,
					rhs_level: waiting_rhs_level,
				});
				*lhs_level += 1;
			}
			let next_lhs_level = if *lhs_level as usize == lhs_num_levels {
				0
			} else {
				*lhs_level
			};
			while (*rhs_level as usize) < rhs_end {
				positions.push(Position {
					owner: Owner::Rhs,
					lhs_level: next_lhs_level,
					rhs_level: *rhs_level,
				});
				*rhs_level += 1;
			}
		};
		for (&lhs_sync, &rhs_sync) in lhs_sync_levels.iter().zip(rhs_sync_levels) {
			append_one_sided_levels(
				&mut positions,
				&mut lhs_level,
				&mut rhs_level,
				lhs_sync as usize,
				rhs_sync as usize,
			);
			positions.push(Position {
				owner: Owner::Sync,
				lhs_level,
				rhs_level,
			});
			lhs_level += 1;
			rhs_level += 1;
		}
		append_one_sided_levels(
			&mut positions,
			&mut lhs_level,
			&mut rhs_level,
			lhs_num_levels,
			rhs_num_levels,
		);
		Self { positions }
	}

	/// The aligned levels that `insert_levels` inserts into the LHS: those only the RHS reads.
	#[must_use]
	pub fn lhs_new_levels_mask(&self) -> Vec<bool> {
		self.positions
			.iter()
			.map(|position| position.owner == Owner::Rhs)
			.collect()
	}

	/// The aligned levels that `insert_levels` inserts into the RHS: those only the LHS reads.
	#[must_use]
	pub fn rhs_new_levels_mask(&self) -> Vec<bool> {
		self.positions
			.iter()
			.map(|position| position.owner == Owner::Lhs)
			.collect()
	}

	/// The aligned synchronization levels.
	#[must_use]
	pub fn sync_positions(&self) -> Vec<Level> {
		self.positions
			.iter()
			.enumerate()
			.filter(|(_, position)| position.owner == Owner::Sync)
			.map(|(index, _)| index as Level)
			.collect()
	}
}

/// Inserts a whole-round waiting self-loop at every original zero-level state.
fn insert_self_loops(nft: &mut Nft, is_dont_care_on_level: &[bool]) {
	let mut loop_word = vec![EPSILON; nft.levels.num_levels];
	for (symbol, &dont_care) in loop_word.iter_mut().zip(is_dont_care_on_level) {
		if dont_care {
			*symbol = DONT_CARE;
		}
	}
	let original_num_states = nft.num_states();
	for state in 0..original_num_states as State {
		if nft.levels.get(state) == 0 {
			nft.insert_word(state, &loop_word, state)
				.expect("a waiting self-loop starts and ends on level zero");
		}
	}
}

fn prepare_operand(
	operand: &Nft,
	new_levels_mask: &[bool],
	jump_mode: JumpMode,
) -> Result<Nft, InvalidComposition> {
	// AppendDontCares reads each jump once, so unwind before alignment. RepeatSymbol may choose the jumps again.
	if jump_mode == JumpMode::AppendDontCares {
		let unwound = operand.unwind_jumps(&[DONT_CARE], jump_mode)?;
		Ok(nft_levels::insert_levels(
			&unwound,
			new_levels_mask,
			jump_mode,
		))
	} else {
		Ok(nft_levels::insert_levels(
			operand,
			new_levels_mask,
			jump_mode,
		))
	}
}

/// Composes `lhs` and `rhs` by padding them to the common levels, adding waiting self-loops, building their
/// composition product, and optionally projecting out the synchronization levels (libmata's
/// `compose_general_reference`, without alphabets).
///
/// # Errors
///
/// When the synchronization vectors are empty, have different lengths, are not strictly increasing, name a level
/// outside its operand, or leave no result level; or when jump unwinding finds invalid operand levels.
///
/// # Panics
///
/// When a padded operand has more states than [`State`] can represent.
pub fn compose_general_reference(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	super::nft_compose::validate_composition_request(
		"compose_general_reference",
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
	)?;
	let schedule = CompositionSchedule::new(
		lhs.levels.num_levels,
		rhs.levels.num_levels,
		lhs_sync_levels,
		rhs_sync_levels,
	);
	let lhs_new_levels_mask = schedule.lhs_new_levels_mask();
	let rhs_new_levels_mask = schedule.rhs_new_levels_mask();
	let sync_levels_to_project_out = schedule.sync_positions();

	let mut lhs_synced = prepare_operand(lhs, &lhs_new_levels_mask, jump_mode)?;
	let mut rhs_synced = prepare_operand(rhs, &rhs_new_levels_mask, jump_mode)?;
	// Two auxiliary states (states from inserted loops) cannot create a product state.
	let lhs_first_aux_state = State::try_from(lhs_synced.num_states()).expect("states fit State");
	let rhs_first_aux_state = State::try_from(rhs_synced.num_states()).expect("states fit State");
	insert_self_loops(&mut lhs_synced, &lhs_new_levels_mask);
	insert_self_loops(&mut rhs_synced, &rhs_new_levels_mask);

	let both_final = |lhs_state, rhs_state| {
		lhs_synced.aut.final_.contains(lhs_state) && rhs_synced.aut.final_.contains(rhs_state)
	};
	let mut result = if lhs_synced.aut.final_.is_empty()
		|| lhs_synced.aut.initial.is_empty()
		|| rhs_synced.aut.initial.is_empty()
		|| rhs_synced.aut.final_.is_empty()
	{
		Nft::new(lhs_synced.levels.num_levels)
	} else {
		nft_product::composition_product(
			&lhs_synced,
			&rhs_synced,
			both_final,
			jump_mode,
			lhs_first_aux_state,
			rhs_first_aux_state,
		)
	};
	if project_out_sync_levels {
		result.trim();
		result = nft_projection::project_out(&result, &sync_levels_to_project_out, jump_mode)?;
	}

	match normalization {
		CompositionNormalization::Full => {
			// remove_epsilon() takes every transition for one level long.
			if jump_mode == JumpMode::NoJump {
				result.remove_epsilon(EPSILON);
			}
			result.trim();
			result = nft_reduce::reduce(&result);
		}
		CompositionNormalization::Trim if !project_out_sync_levels => result.trim(),
		CompositionNormalization::None
		| CompositionNormalization::GeneratedOnly
		| CompositionNormalization::Auto
		| CompositionNormalization::Trim => {}
	}
	Ok(result)
}

#[cfg(test)]
mod tests {
	use std::collections::{HashSet, VecDeque};

	use super::*;
	use crate::Symbol;

	fn nft(
		num_levels: usize,
		levels: &[Level],
		initial: &[State],
		final_: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nft {
		let mut aut = Nft::with_states(levels.len(), num_levels);
		aut.levels.levels = levels.to_vec();
		for &state in initial {
			aut.aut.initial.insert(state);
		}
		for &state in final_ {
			aut.aut.final_.insert(state);
		}
		for &(source, symbol, target) in transitions {
			aut.aut.add_transition(source, symbol, target);
		}
		aut
	}

	/// Concrete-tape membership of an unwound result; [`DONT_CARE`] is a wildcard except for [`EPSILON`].
	fn accepts(result: &Nft, words: &[Vec<Symbol>]) -> bool {
		assert_eq!(words.len(), result.levels.num_levels);
		let result = result
			.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
			.expect("valid result levels");
		let mut queue = VecDeque::new();
		let mut visited = HashSet::new();
		for state in &result.aut.initial {
			let positions = vec![0; words.len()];
			queue.push_back((state, positions.clone()));
			visited.insert((state, positions));
		}
		while let Some((state, positions)) = queue.pop_front() {
			if result.aut.final_.contains(state)
				&& positions
					.iter()
					.zip(words)
					.all(|(&position, word)| position == word.len())
			{
				return true;
			}
			let level = result.levels.get(state) as usize;
			let position = positions[level];
			for post in result.aut.delta.state_post(state).iter() {
				for &target in &post.targets {
					if post.symbol == EPSILON {
						// EPSILON may change state silently, or consume a literal EPSILON on this tape.
						if visited.insert((target, positions.clone())) {
							queue.push_back((target, positions.clone()));
						}
					}
					let matches = position < words[level].len()
						&& (post.symbol == words[level][position]
							|| (post.symbol == DONT_CARE && words[level][position] != EPSILON));
					if matches {
						let mut next = positions.clone();
						next[level] += 1;
						if visited.insert((target, next.clone())) {
							queue.push_back((target, next));
						}
					}
				}
			}
		}
		false
	}

	#[test]
	fn schedule_with_two_synchronization_blocks() {
		let schedule = CompositionSchedule::new(5, 4, &[2, 4], &[1, 2]);
		assert_eq!(
			schedule.positions,
			[
				Position {
					owner: Owner::Lhs,
					lhs_level: 0,
					rhs_level: 0
				},
				Position {
					owner: Owner::Lhs,
					lhs_level: 1,
					rhs_level: 0
				},
				Position {
					owner: Owner::Rhs,
					lhs_level: 2,
					rhs_level: 0
				},
				Position {
					owner: Owner::Sync,
					lhs_level: 2,
					rhs_level: 1
				},
				Position {
					owner: Owner::Lhs,
					lhs_level: 3,
					rhs_level: 2
				},
				Position {
					owner: Owner::Sync,
					lhs_level: 4,
					rhs_level: 2
				},
				Position {
					owner: Owner::Rhs,
					lhs_level: 0,
					rhs_level: 3
				},
			]
		);
		assert_eq!(
			schedule.lhs_new_levels_mask(),
			[false, false, true, false, false, false, true]
		);
		assert_eq!(
			schedule.rhs_new_levels_mask(),
			[true, true, false, false, true, false, false]
		);
		assert_eq!(schedule.sync_positions(), [3, 5]);
	}

	#[test]
	fn multiple_synchronization_levels_and_one_sided_rounds() {
		let (a_sym, b_sym, c_sym, d_sym, x_sym, y_sym) = (
			Symbol::from(b'a'),
			Symbol::from(b'b'),
			Symbol::from(b'c'),
			Symbol::from(b'd'),
			Symbol::from(b'x'),
			Symbol::from(b'y'),
		);
		// [A, X, Y], with an optional second round (c, EPSILON, EPSILON).
		let lhs = nft(
			3,
			&[0, 1, 2, 0, 1, 2, 0],
			&[0],
			&[3, 6],
			&[
				(0, a_sym, 1),
				(1, x_sym, 2),
				(2, y_sym, 3),
				(3, c_sym, 4),
				(4, EPSILON, 5),
				(5, EPSILON, 6),
			],
		);
		// [X, B, Y], with an optional second round (EPSILON, d, EPSILON).
		let rhs = nft(
			3,
			&[0, 1, 2, 0, 1, 2, 0],
			&[0],
			&[3, 6],
			&[
				(0, x_sym, 1),
				(1, b_sym, 2),
				(2, y_sym, 3),
				(3, EPSILON, 4),
				(4, d_sym, 5),
				(5, EPSILON, 6),
			],
		);
		let result = compose_general_reference(
			&lhs,
			&rhs,
			&[1, 2],
			&[0, 2],
			true,
			JumpMode::RepeatSymbol,
			CompositionNormalization::Auto,
		)
		.unwrap();
		assert_eq!(result.levels.num_levels, 2);
		for accepted in [
			[vec![a_sym], vec![b_sym]],
			[vec![a_sym, c_sym], vec![b_sym]],
			[vec![a_sym], vec![b_sym, d_sym]],
			[vec![a_sym, c_sym], vec![b_sym, d_sym]],
		] {
			assert!(accepts(&result, &accepted), "{accepted:?}");
		}
		for rejected in [
			[vec![a_sym], vec![]],
			[vec![c_sym], vec![d_sym]],
			[vec![a_sym, c_sym, c_sym], vec![b_sym]],
			[vec![a_sym], vec![b_sym, b_sym]],
		] {
			assert!(!accepts(&result, &rejected));
		}
	}

	#[test]
	fn dont_care_synchronizes_with_epsilon_but_epsilon_is_not_a_wildcard() {
		let (a_sym, b_sym, d_sym, x_sym) = (
			Symbol::from(b'a'),
			Symbol::from(b'b'),
			Symbol::from(b'd'),
			Symbol::from(b'x'),
		);
		let lhs = nft(
			2,
			&[0, 1, 0],
			&[0],
			&[2],
			&[(0, a_sym, 1), (1, DONT_CARE, 2)],
		);
		let rhs = nft(
			2,
			&[0, 1, 0, 1, 0],
			&[0],
			&[0, 2, 4],
			&[(0, x_sym, 1), (1, b_sym, 2), (0, EPSILON, 3), (3, d_sym, 4)],
		);
		let compose = |lhs: &Nft| {
			compose_general_reference(
				lhs,
				&rhs,
				&[1],
				&[0],
				true,
				JumpMode::RepeatSymbol,
				CompositionNormalization::Auto,
			)
			.unwrap()
		};
		let dont_care = compose(&lhs);
		assert!(accepts(&dont_care, &[vec![a_sym], vec![b_sym]]));
		assert!(accepts(&dont_care, &[vec![a_sym], vec![d_sym]]));
		assert!(accepts(&dont_care, &[vec![a_sym], vec![]]));
		assert!(!accepts(&dont_care, &[vec![], vec![b_sym]]));

		let full = compose_general_reference(
			&lhs,
			&rhs,
			&[1],
			&[0],
			true,
			JumpMode::NoJump,
			CompositionNormalization::Full,
		)
		.unwrap();
		assert!(accepts(&full, &[vec![a_sym], vec![b_sym]]));
		assert!(accepts(&full, &[vec![a_sym], vec![d_sym]]));
		assert!(accepts(&full, &[vec![a_sym], vec![]]));
		assert!(!accepts(&full, &[vec![], vec![b_sym]]));

		let trimmed = compose_general_reference(
			&lhs,
			&rhs,
			&[1],
			&[0],
			false,
			JumpMode::NoJump,
			CompositionNormalization::Trim,
		)
		.unwrap();
		assert!(
			trimmed
				.aut
				.get_useful_states()
				.into_iter()
				.all(|useful| useful)
		);

		let lhs_epsilon = nft(2, &[0, 1, 0], &[0], &[2], &[(0, a_sym, 1), (1, EPSILON, 2)]);
		let epsilon = compose(&lhs_epsilon);
		assert!(accepts(&epsilon, &[vec![a_sym], vec![d_sym]]));
		assert!(!accepts(&epsilon, &[vec![a_sym], vec![b_sym]]));
	}

	#[test]
	fn append_dont_cares_unwinds_jumps_before_alignment() {
		let (a_sym, b_sym, c_sym, d_sym, x_sym, y_sym) = (
			Symbol::from(b'a'),
			Symbol::from(b'b'),
			Symbol::from(b'c'),
			Symbol::from(b'd'),
			Symbol::from(b'x'),
			Symbol::from(b'y'),
		);
		// [A, X, C]: (a, -, c) jumps over X, and (y, -, -) jumps over X and C.
		let lhs = nft(
			3,
			&[0, 2],
			&[0],
			&[0],
			&[(0, a_sym, 1), (1, c_sym, 0), (0, y_sym, 0)],
		);
		// [X, B]: (x, b), (a, b), or (EPSILON, d).
		let rhs = nft(
			2,
			&[0, 1, 1, 1],
			&[0],
			&[0],
			&[
				(0, x_sym, 1),
				(1, b_sym, 0),
				(0, a_sym, 3),
				(3, b_sym, 0),
				(0, EPSILON, 2),
				(2, d_sym, 0),
			],
		);
		for jump_mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			let result = compose_general_reference(
				&lhs,
				&rhs,
				&[1],
				&[0],
				true,
				jump_mode,
				CompositionNormalization::Auto,
			)
			.unwrap();
			assert!(accepts(&result, &[vec![a_sym], vec![c_sym], vec![b_sym]]));
			assert!(!accepts(&result, &[vec![a_sym], vec![], vec![b_sym]]));
			let dont_cares = jump_mode == JumpMode::AppendDontCares;
			assert_eq!(
				accepts(&result, &[vec![a_sym], vec![c_sym], vec![d_sym]]),
				dont_cares
			);
			assert_eq!(
				accepts(&result, &[vec![a_sym], vec![c_sym], vec![]]),
				dont_cares
			);
		}
	}

	#[test]
	fn invalid_requests_are_rejected() {
		let one = Nft::new(1);
		let three = Nft::new(3);
		for (lhs_levels, rhs_levels, project) in [
			(&[][..], &[][..], false),
			(&[0][..], &[][..], false),
			(&[0][..], &[3][..], false),
			(&[1, 0][..], &[0, 1][..], false),
			(&[1, 1][..], &[0, 1][..], false),
			(&[3][..], &[0][..], false),
		] {
			assert!(
				compose_general_reference(
					&three,
					&three,
					lhs_levels,
					rhs_levels,
					project,
					JumpMode::RepeatSymbol,
					CompositionNormalization::Auto,
				)
				.is_err(),
				"lhs {lhs_levels:?}, rhs {rhs_levels:?}"
			);
		}
		assert!(
			compose_general_reference(
				&one,
				&one,
				&[0],
				&[0],
				true,
				JumpMode::RepeatSymbol,
				CompositionNormalization::Auto,
			)
			.is_err()
		);
	}
}
