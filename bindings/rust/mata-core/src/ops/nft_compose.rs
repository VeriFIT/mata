//! The public composition of NFTs and the application of an NFT (libmata's `compose`, `compose_fast`,
//! `compose_fast_no_jump` and `Nft::apply` in `src/nft/composition.cc` and `src/nft/nft.cc`): the checks
//! that pick an engine, and the dispatch to the fast and the general composers.

use crate::nft::{DONT_CARE, JumpMode, Level};
use crate::{EPSILON, Nfa, Nft, State, Symbol};

use super::nft_compose_fast::{self as fast, CursorOperand};
use super::nft_composition::{CompositionNormalization, InvalidComposition};
use super::nft_normalize::normalize_fully;
use super::{nft_compose_general, nft_projection};

/// The composition engine selected by the public [`compose`] (libmata's `CompositionMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompositionMode {
	/// A single synchronization level, rejecting every jump `JumpMode::NoJump` does not read.
	FastNoJump,
	/// Fast composition for one synchronization level where it reads the operands alike, general otherwise.
	#[default]
	Auto,
	/// Direct general composition where possible, with the reference pipeline as its fallback.
	General,
}

/// Checks that `level` names a level of the `side` operand (libmata's `check_sync_level_in_range`).
pub(crate) fn check_sync_level_in_range(
	caller: &str,
	side: &str,
	nft: &Nft,
	level: Level,
) -> Result<(), InvalidComposition> {
	if level as usize >= nft.levels.num_levels {
		return Err(InvalidComposition(format!(
			"{caller}: synchronization level {level} is out of range for the {side} NFT with {} levels.",
			nft.levels.num_levels
		)));
	}
	Ok(())
}

/// Checks that synchronizing `num_sync_levels` levels leaves at least one result level (libmata's
/// `check_result_num_of_levels`).
pub(crate) fn check_result_num_of_levels(
	caller: &str,
	lhs: &Nft,
	rhs: &Nft,
	num_sync_levels: usize,
	project_out_sync_levels: bool,
) -> Result<(), InvalidComposition> {
	let removed = num_sync_levels * if project_out_sync_levels { 2 } else { 1 };
	let kept = lhs.levels.num_levels + rhs.levels.num_levels;
	if kept <= removed {
		return Err(InvalidComposition(format!(
			"{caller}: composing {} and {} levels on {num_sync_levels} synchronization level(s){} leaves no levels.",
			lhs.levels.num_levels,
			rhs.levels.num_levels,
			if project_out_sync_levels {
				" projected out"
			} else {
				""
			}
		)));
	}
	Ok(())
}

fn check_sync_levels(
	caller: &str,
	side: &str,
	nft: &Nft,
	sync_levels: &[Level],
) -> Result<(), InvalidComposition> {
	// The composition subtracts consecutive levels unsigned, so sorting and deduplicating is not enough.
	if sync_levels.windows(2).any(|pair| pair[0] >= pair[1]) {
		return Err(InvalidComposition(format!(
			"{caller}: the {side} synchronization levels must be strictly increasing."
		)));
	}
	check_sync_level_in_range(
		caller,
		side,
		nft,
		*sync_levels
			.last()
			.expect("a nonempty synchronization vector"),
	)
}

/// Checks everything the composition engines assume about a request (libmata's
/// `validate_composition_request`).
pub(crate) fn validate_composition_request(
	caller: &str,
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
) -> Result<(), InvalidComposition> {
	if lhs_sync_levels.len() != rhs_sync_levels.len() || lhs_sync_levels.is_empty() {
		return Err(InvalidComposition(format!(
			"{caller}: requires a non-empty pair of synchronization level vectors of the same size: got sizes {} and {}.",
			lhs_sync_levels.len(),
			rhs_sync_levels.len()
		)));
	}
	check_sync_levels(caller, "lhs", lhs, lhs_sync_levels)?;
	check_sync_levels(caller, "rhs", rhs, rhs_sync_levels)?;
	check_result_num_of_levels(
		caller,
		lhs,
		rhs,
		lhs_sync_levels.len(),
		project_out_sync_levels,
	)
}

/// Calls `on_violation(source, symbol, target)` on the first transition of `nft` that `JumpMode::NoJump`
/// does not read, and returns whether there is none: every transition goes to the next level of its round,
/// except fast EPSILON transitions, EPSILON from level 0 to level 0 (libmata's `has_no_jump_shape`).
///
/// # Panics
///
/// When a state of a transition has no level.
pub fn has_no_jump_shape(nft: &Nft, mut on_violation: impl FnMut(State, Symbol, State)) -> bool {
	let levels = &nft.levels;
	for (source, post) in nft.aut.delta.posts().iter().enumerate() {
		let source = source as State;
		let source_level = levels.get(source);
		let next_level = levels.next_level_after(source_level);
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let target_level = levels.get(target);
				if target_level != next_level
					&& !(symbol_post.symbol == EPSILON && source_level == 0 && target_level == 0)
				{
					on_violation(source, symbol_post.symbol, target);
					return false;
				}
			}
		}
	}
	true
}

/// Whether the fast composer reads `nft` as it is under `jump_mode`, without a cursor over its jumps: every
/// transition goes up by one level, or, under `JumpMode::RepeatSymbol`, is an EPSILON transition over a whole
/// round from level 0 (libmata's `has_no_cursor_jumps`). An NFT with a state without a level does not qualify.
#[must_use]
pub fn has_no_cursor_jumps(nft: &Nft, jump_mode: JumpMode) -> bool {
	let num_levels = nft.levels.num_levels;
	if nft.levels.len() < nft.num_states() {
		return false;
	}
	for (source, post) in nft.aut.delta.posts().iter().enumerate() {
		let source_level = nft.levels.get(source as State) as usize;
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let end = match nft.levels.get(target) {
					0 => num_levels,
					level => level as usize,
				};
				if end <= source_level
					|| (end > source_level + 1
						&& !(jump_mode == JumpMode::RepeatSymbol
							&& symbol_post.symbol == EPSILON
							&& end == num_levels
							&& source_level == 0))
				{
					return false;
				}
			}
		}
	}
	true
}

/// Checks that `caller`'s `side` operand `nft` has only transitions `JumpMode::NoJump` reads (libmata's
/// `check_no_jump_shape`; see [`has_no_jump_shape`]).
///
/// # Errors
///
/// Names the first offending transition.
pub fn check_no_jump_shape(caller: &str, side: &str, nft: &Nft) -> Result<(), InvalidComposition> {
	let mut message = None;
	has_no_jump_shape(nft, |source, symbol, target| {
		message = Some(format!(
			"{caller}: the {side} transition {source} -{symbol}-> {target} goes from level {} to level {}, \
			 which JumpMode::NoJump does not read: a transition goes to the next level, or is an EPSILON \
			 transition from level 0 to level 0.",
			nft.levels.get(source),
			nft.levels.get(target)
		));
	});
	message.map_or(Ok(()), |message| Err(InvalidComposition(message)))
}

/// Whether the fast composition, which reads `nft` with `JumpMode::NoJump`, composes it as the general
/// composition does under `jump_mode`, up to the placement of EPSILON: no jump transitions, no `DONT_CARE`, and
/// EPSILON only on fast EPSILON transitions, which a one-level `nft` and `JumpMode::AppendDontCares` do not
/// allow (libmata's `reads_jump_mode_alike`).
///
/// # Panics
///
/// When a state of a transition has no level.
#[must_use]
pub fn reads_jump_mode_alike(nft: &Nft, jump_mode: JumpMode) -> bool {
	const _: () = assert!(
		DONT_CARE + 1 == EPSILON,
		"DONT_CARE and EPSILON sort last in a state post"
	);
	let allows_fast_epsilon = nft.levels.num_levels > 1 && jump_mode != JumpMode::AppendDontCares;
	let levels = &nft.levels;
	for (source, post) in nft.aut.delta.posts().iter().enumerate() {
		for symbol_post in post
			.iter()
			.rev()
			.take_while(|post| post.symbol >= DONT_CARE)
		{
			if symbol_post.symbol == DONT_CARE || !allows_fast_epsilon {
				return false;
			}
		}
		let source_level = levels.get(source as State);
		let next_level = levels.next_level_after(source_level);
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let target_level: Level = levels.get(target);
				if target_level != next_level
					&& !(symbol_post.symbol == EPSILON && source_level == 0 && target_level == 0)
				{
					return false;
				}
			}
		}
	}
	true
}

/// The validated common body of the fast public wrappers (libmata's `compose_fast_checked`).
#[allow(clippy::too_many_arguments)]
fn compose_fast_checked(
	caller: &str,
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
	check_operands: bool,
) -> Result<Nft, InvalidComposition> {
	check_sync_level_in_range(caller, "lhs", lhs, lhs_sync_level)?;
	check_sync_level_in_range(caller, "rhs", rhs, rhs_sync_level)?;
	check_result_num_of_levels(caller, lhs, rhs, 1, project_out_sync_levels)?;

	let cursors = if jump_mode == JumpMode::NoJump {
		if check_operands {
			for side in ["lhs", "rhs"] {
				let operand = if side == "lhs" { lhs } else { rhs };
				check_no_jump_shape(caller, side, operand)?;
			}
		}
		None
	} else if lhs.levels.num_levels <= 3
		&& rhs.levels.num_levels <= 3
		&& has_no_cursor_jumps(lhs, jump_mode)
		&& has_no_cursor_jumps(rhs, jump_mode)
	{
		None
	} else {
		let lhs_cursor =
			CursorOperand::new(lhs, jump_mode, lhs_sync_level).map_err(InvalidComposition)?;
		let rhs_cursor =
			CursorOperand::new(rhs, jump_mode, rhs_sync_level).map_err(InvalidComposition)?;
		(lhs_cursor.has_jumps() || rhs_cursor.has_jumps()).then_some((lhs_cursor, rhs_cursor))
	};
	let small_full = normalization == CompositionNormalization::Full
		&& lhs.num_states() <= 8
		&& rhs.num_states() <= 8;
	let record_generated = normalization == CompositionNormalization::GeneratedOnly || small_full;
	let mut result = if let Some((lhs, rhs)) = &cursors {
		fast::compose_at_once(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out_sync_levels,
			record_generated,
		)
	} else if normalization == CompositionNormalization::Trim
		|| (normalization == CompositionNormalization::Full && !small_full)
	{
		fast::compose_trimmed(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out_sync_levels,
		)
	} else {
		fast::compose_at_once(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out_sync_levels,
			record_generated,
		)
	};
	// Operands with real jumps and small `Full` operands are composed forward only, so trim them here.
	if (small_full
		|| cursors.is_some()
			&& matches!(
				normalization,
				CompositionNormalization::Trim | CompositionNormalization::Full
			))
		&& !project_out_sync_levels
	{
		result.trim();
	}
	if normalization == CompositionNormalization::Full {
		normalize_fully(&mut result);
	}
	Ok(result)
}

/// Composes two NFTs on one synchronization level with the fast engine (libmata's `algorithms::compose_fast`).
///
/// # Errors
///
/// When a synchronization level is out of range, no result level remains, or an operand is invalid for
/// `jump_mode`.
#[allow(clippy::too_many_arguments)]
pub fn compose_fast(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	compose_fast_checked(
		"compose_fast",
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out_sync_levels,
		jump_mode,
		normalization,
		true,
	)
}

/// Fast composition under `JumpMode::NoJump` (libmata's `algorithms::compose_fast_no_jump`).
///
/// # Errors
///
/// As [`compose_fast`], with a transition named when an operand has a shape `NoJump` does not read.
pub fn compose_fast_no_jump(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	compose_fast_checked(
		"compose_fast_no_jump",
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out_sync_levels,
		JumpMode::NoJump,
		normalization,
		true,
	)
}

/// Public mode-selecting composition (libmata's `mata::nft::compose`).
///
/// # Errors
///
/// When the request is invalid, `mode` imposes a restriction the arguments violate, or the selected engine
/// rejects an operand.
#[allow(clippy::too_many_arguments)]
pub fn compose(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	composition_mode: CompositionMode,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	validate_composition_request(
		"compose",
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
	)?;
	match composition_mode {
		CompositionMode::FastNoJump => {
			if jump_mode != JumpMode::NoJump {
				return Err(InvalidComposition(
					"FastNoJump composition mode only supports NoJump jump mode.".to_owned(),
				));
			}
			if lhs_sync_levels.len() != 1 || rhs_sync_levels.len() != 1 {
				return Err(InvalidComposition(
					"FastNoJump composition mode only supports a single synchronization level per NFT."
						.to_owned(),
				));
			}
			compose_fast_checked(
				"compose",
				lhs,
				rhs,
				lhs_sync_levels[0],
				rhs_sync_levels[0],
				project_out_sync_levels,
				JumpMode::NoJump,
				normalization,
				true,
			)
		}
		CompositionMode::Auto
			if lhs_sync_levels.len() == 1
				&& (jump_mode == JumpMode::NoJump
					|| (reads_jump_mode_alike(lhs, jump_mode)
						&& reads_jump_mode_alike(rhs, jump_mode))) =>
		{
			compose_fast_checked(
				"compose",
				lhs,
				rhs,
				lhs_sync_levels[0],
				rhs_sync_levels[0],
				project_out_sync_levels,
				JumpMode::NoJump,
				normalization,
				jump_mode == JumpMode::NoJump,
			)
		}
		CompositionMode::Auto | CompositionMode::General => nft_compose_general::compose_general(
			lhs,
			rhs,
			lhs_sync_levels,
			rhs_sync_levels,
			project_out_sync_levels,
			jump_mode,
			normalization,
		),
	}
}

impl Nft {
	/// Applies this transducer to `nfa` on `level_to_apply_on` (libmata's `Nft::apply(const Nfa&, …)`).
	/// Projection requests the trimmed fast composition, as libmata does.
	///
	/// # Errors
	///
	/// When `level_to_apply_on` is out of range, projection would leave no result level, or the selected
	/// composition engine rejects an operand.
	pub fn apply(
		&self,
		nfa: &Nfa,
		level_to_apply_on: Level,
		project_out_applied_level: bool,
		jump_mode: JumpMode,
	) -> Result<Nft, InvalidComposition> {
		compose(
			&Nft::from_nfa(nfa.clone(), 1, 0),
			self,
			&[0],
			&[level_to_apply_on],
			project_out_applied_level,
			jump_mode,
			CompositionMode::Auto,
			if project_out_applied_level {
				CompositionNormalization::Trim
			} else {
				CompositionNormalization::Auto
			},
		)
	}

	/// Applies this transducer to `word` (libmata's `Nft::apply(const Word&, …)`), using the direct projected
	/// literal construction where eligible and otherwise composing with [`Nfa::from_word`].
	///
	/// # Errors
	///
	/// As [`Nft::apply`].
	pub fn apply_word(
		&self,
		word: &[Symbol],
		level_to_apply_on: Level,
		project_out_applied_level: bool,
		jump_mode: JumpMode,
	) -> Result<Nft, InvalidComposition> {
		if project_out_applied_level
			&& self.levels.num_levels == 2
			&& level_to_apply_on < 2
			&& let Some(result) =
				nft_projection::apply_projected_literal(self, word, level_to_apply_on)
		{
			return Ok(result);
		}
		self.apply(
			&Nfa::from_word(word),
			level_to_apply_on,
			project_out_applied_level,
			jump_mode,
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// An NFT of `num_levels` levels with the states on `levels`, 0 initial and final, and `transitions`.
	fn nft(num_levels: usize, levels: &[Level], transitions: &[(State, Symbol, State)]) -> Nft {
		let mut nft = Nft::with_states(levels.len(), num_levels);
		for (state, &level) in levels.iter().enumerate() {
			nft.levels.set(state as State, level);
		}
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		for &(source, symbol, target) in transitions {
			nft.aut.add_transition(source, symbol, target);
		}
		nft
	}

	const ALL_MODES: [JumpMode; 3] = [
		JumpMode::RepeatSymbol,
		JumpMode::AppendDontCares,
		JumpMode::NoJump,
	];

	#[test]
	fn plain_rounds_read_alike_in_every_mode() {
		let pairs = nft(2, &[0, 1], &[(0, 1, 1), (1, 2, 0)]);
		assert!(has_no_jump_shape(&pairs, |_, _, _| panic!("no violation")));
		for mode in ALL_MODES {
			assert!(has_no_cursor_jumps(&pairs, mode));
			assert!(reads_jump_mode_alike(&pairs, mode));
		}
		assert!(check_no_jump_shape("compose", "lhs", &pairs).is_ok());
	}

	#[test]
	fn fast_epsilon_is_in_shape_but_not_alike_under_append_dont_cares() {
		let fast = nft(2, &[0, 1, 0], &[(0, 1, 1), (1, 2, 0), (0, EPSILON, 2)]);
		assert!(has_no_jump_shape(&fast, |_, _, _| panic!("no violation")));
		assert!(reads_jump_mode_alike(&fast, JumpMode::RepeatSymbol));
		assert!(reads_jump_mode_alike(&fast, JumpMode::NoJump));
		assert!(!reads_jump_mode_alike(&fast, JumpMode::AppendDontCares));
		// The fast EPSILON transition is a whole-round jump for the cursor check.
		assert!(has_no_cursor_jumps(&fast, JumpMode::RepeatSymbol));
		assert!(!has_no_cursor_jumps(&fast, JumpMode::NoJump));
		assert!(!has_no_cursor_jumps(&fast, JumpMode::AppendDontCares));
	}

	#[test]
	fn one_level_epsilon_is_in_shape_but_never_alike() {
		let one = nft(1, &[0, 0], &[(0, 1, 1), (1, EPSILON, 0)]);
		assert!(has_no_jump_shape(&one, |_, _, _| panic!("no violation")));
		for mode in ALL_MODES {
			assert!(!reads_jump_mode_alike(&one, mode));
		}
		let letters = nft(1, &[0, 0], &[(0, 1, 1), (1, 2, 0)]);
		for mode in ALL_MODES {
			assert!(reads_jump_mode_alike(&letters, mode));
			assert!(has_no_cursor_jumps(&letters, mode));
		}
	}

	#[test]
	fn epsilon_on_an_inner_level_is_a_letter() {
		// EPSILON to the next level keeps the shape; the composers read it as a letter there.
		let inner = nft(2, &[0, 1], &[(0, 1, 1), (1, EPSILON, 0)]);
		assert!(has_no_jump_shape(&inner, |_, _, _| panic!("no violation")));
		assert!(reads_jump_mode_alike(&inner, JumpMode::RepeatSymbol));
		assert!(!reads_jump_mode_alike(&inner, JumpMode::AppendDontCares));
	}

	#[test]
	fn dont_care_is_in_shape_but_not_alike() {
		let dont_care = nft(2, &[0, 1], &[(0, DONT_CARE, 1), (1, 2, 0)]);
		assert!(has_no_jump_shape(&dont_care, |_, _, _| panic!(
			"no violation"
		)));
		assert!(has_no_cursor_jumps(&dont_care, JumpMode::RepeatSymbol));
		for mode in ALL_MODES {
			assert!(!reads_jump_mode_alike(&dont_care, mode));
		}
	}

	#[test]
	fn a_jump_breaks_the_shape_and_names_the_first_transition() {
		// 0 -1-> 0 spans both levels of a round: a jump.
		let jump = nft(2, &[0, 1], &[(0, 1, 0), (0, 2, 1), (1, 3, 0)]);
		let mut seen = Vec::new();
		assert!(!has_no_jump_shape(&jump, |source, symbol, target| {
			seen.push((source, symbol, target));
		}));
		assert_eq!(seen, [(0, 1, 0)]);
		assert_eq!(
			check_no_jump_shape("compose_fast", "rhs", &jump)
				.unwrap_err()
				.0,
			"compose_fast: the rhs transition 0 -1-> 0 goes from level 0 to level 0, which \
			 JumpMode::NoJump does not read: a transition goes to the next level, or is an EPSILON \
			 transition from level 0 to level 0."
		);
		for mode in ALL_MODES {
			assert!(!reads_jump_mode_alike(&jump, mode));
			assert!(!has_no_cursor_jumps(&jump, mode));
		}
	}

	#[test]
	fn cursor_check_rejects_backward_and_partial_jumps() {
		// 1 -> 1 on level 1 goes back to its own level.
		let back = nft(3, &[0, 1, 2], &[(0, 1, 1), (1, 2, 1), (1, 3, 2), (2, 4, 0)]);
		assert!(!has_no_cursor_jumps(&back, JumpMode::RepeatSymbol));
		// EPSILON from level 0 over two of three levels is not a whole round.
		let partial = nft(
			3,
			&[0, 1, 2],
			&[(0, 1, 1), (1, 2, 2), (2, 3, 0), (0, EPSILON, 2)],
		);
		assert!(!has_no_cursor_jumps(&partial, JumpMode::RepeatSymbol));
		// A letter over the whole round from level 0 is a jump in every mode.
		let letter_round = nft(3, &[0, 1, 2], &[(0, 1, 1), (1, 2, 2), (2, 3, 0), (0, 5, 0)]);
		for mode in ALL_MODES {
			assert!(!has_no_cursor_jumps(&letter_round, mode));
		}
		// A whole-round EPSILON from an inner level is not the fast kind.
		let inner_round = nft(
			3,
			&[0, 1, 2],
			&[(0, 1, 1), (1, 2, 2), (2, 3, 0), (1, EPSILON, 0)],
		);
		assert!(!has_no_cursor_jumps(&inner_round, JumpMode::RepeatSymbol));
	}

	#[test]
	fn cursor_check_needs_every_level() {
		let mut short = nft(2, &[0, 1], &[(0, 1, 1), (1, 2, 0)]);
		short.aut.add_transition(1, 3, 2);
		assert!(short.levels.len() < short.num_states());
		assert!(!has_no_cursor_jumps(&short, JumpMode::RepeatSymbol));
	}

	#[test]
	fn empty_nft_reads_alike() {
		let empty = Nft::new(3);
		assert!(has_no_jump_shape(&empty, |_, _, _| panic!("no violation")));
		for mode in ALL_MODES {
			assert!(has_no_cursor_jumps(&empty, mode));
			assert!(reads_jump_mode_alike(&empty, mode));
		}
	}

	#[test]
	fn invalid_requests_match_libmata_messages() {
		let two = Nft::new(2);
		let one = Nft::new(1);
		assert_eq!(
			validate_composition_request("compose", &two, &two, &[], &[], true)
				.unwrap_err()
				.0,
			"compose: requires a non-empty pair of synchronization level vectors of the same size: got sizes 0 and 0."
		);
		assert_eq!(
			validate_composition_request("compose", &two, &two, &[0], &[0, 1], true)
				.unwrap_err()
				.0,
			"compose: requires a non-empty pair of synchronization level vectors of the same size: got sizes 1 and 2."
		);
		assert_eq!(
			validate_composition_request("compose", &two, &two, &[1, 1], &[0, 1], false)
				.unwrap_err()
				.0,
			"compose: the lhs synchronization levels must be strictly increasing."
		);
		assert_eq!(
			validate_composition_request("compose", &two, &two, &[0, 2], &[0, 1], false)
				.unwrap_err()
				.0,
			"compose: synchronization level 2 is out of range for the lhs NFT with 2 levels."
		);
		assert_eq!(
			validate_composition_request("compose", &one, &one, &[0], &[0], true)
				.unwrap_err()
				.0,
			"compose: composing 1 and 1 levels on 1 synchronization level(s) projected out leaves no levels."
		);
		assert_eq!(
			check_sync_level_in_range("compose_fast", "rhs", &two, 2)
				.unwrap_err()
				.0,
			"compose_fast: synchronization level 2 is out of range for the rhs NFT with 2 levels."
		);
		assert_eq!(
			check_result_num_of_levels("compose_fast_no_jump", &one, &one, 1, true)
				.unwrap_err()
				.0,
			"compose_fast_no_jump: composing 1 and 1 levels on 1 synchronization level(s) projected out leaves no levels."
		);
	}

	#[test]
	fn mode_and_wrapper_errors_match_libmata() {
		let pairs = nft(2, &[0, 1], &[(0, 1, 1), (1, 2, 0)]);
		assert_eq!(
			compose(
				&pairs,
				&pairs,
				&[1],
				&[0],
				true,
				JumpMode::RepeatSymbol,
				CompositionMode::FastNoJump,
				CompositionNormalization::Auto,
			)
			.unwrap_err()
			.0,
			"FastNoJump composition mode only supports NoJump jump mode."
		);
		assert_eq!(
			compose(
				&pairs,
				&pairs,
				&[0, 1],
				&[0, 1],
				false,
				JumpMode::NoJump,
				CompositionMode::FastNoJump,
				CompositionNormalization::Auto,
			)
			.unwrap_err()
			.0,
			"FastNoJump composition mode only supports a single synchronization level per NFT."
		);

		let jump = nft(2, &[0, 1], &[(0, 1, 0), (0, 2, 1), (1, 3, 0)]);
		assert_eq!(
			compose_fast_no_jump(&jump, &pairs, 1, 0, true, CompositionNormalization::Auto,)
				.unwrap_err()
				.0,
			"compose_fast_no_jump: the lhs transition 0 -1-> 0 goes from level 0 to level 0, which JumpMode::NoJump does not read: a transition goes to the next level, or is an EPSILON transition from level 0 to level 0."
		);
		assert_eq!(
			pairs
				.apply(&Nfa::from_word(&[1]), 2, true, JumpMode::RepeatSymbol)
				.unwrap_err()
				.0,
			"compose: synchronization level 2 is out of range for the rhs NFT with 2 levels."
		);
	}

	#[test]
	fn fast_normalization_preserves_rounds_with_padding_and_jumps() {
		let plain = nft(2, &[0, 1, 0], &[(0, EPSILON, 2), (2, 1, 1), (1, 2, 0)]);
		let jumped = nft(2, &[0], &[(0, 2, 0)]);
		let rhs = nft(2, &[0, 1], &[(0, 2, 1), (1, 3, 0)]);
		for (lhs, symbol, mode) in [
			(&plain, 1, JumpMode::NoJump),
			(&jumped, 2, JumpMode::RepeatSymbol),
			(&jumped, 2, JumpMode::AppendDontCares),
		] {
			for normalization in [
				CompositionNormalization::GeneratedOnly,
				CompositionNormalization::Full,
			] {
				for project in [false, true] {
					let result =
						compose_fast(lhs, &rhs, 1, 0, project, mode, normalization).unwrap();
					let mut words = vec![vec![symbol]];
					if !project {
						words.push(vec![2]);
					}
					words.push(vec![3]);
					assert!(
						result
							.is_in_lang_by_levels(&words, false, mode, true)
							.unwrap()
					);
					*words.last_mut().unwrap() = vec![4];
					assert!(
						!result
							.is_in_lang_by_levels(&words, false, mode, true)
							.unwrap()
					);
				}
			}
		}
	}

	#[test]
	fn long_word_application_uses_the_direct_literal_path() {
		// The direct path amortizes its reachability index only with at least 2^21 / word.len() states.
		let mut transducer = Nft::with_states(512, 2);
		transducer.aut.initial.insert(0);
		transducer.aut.final_.insert(0);
		for state in 0..512 as State {
			transducer.levels.set(state, (state % 2) as Level);
			transducer
				.aut
				.add_transition(state, (state % 2) + 1, (state + 1) % 512);
		}
		let word = vec![1; 4_096];
		let direct = transducer
			.apply_word(&word, 0, true, JumpMode::RepeatSymbol)
			.expect("valid application");
		let literal = nft_projection::apply_projected_literal(&transducer, &word, 0)
			.expect("the long literal is eligible");
		assert_eq!(
			crate::flat::encode_nft(&direct),
			crate::flat::encode_nft(&literal)
		);

		let fallback = transducer
			.apply(&Nfa::from_word(&word), 0, true, JumpMode::RepeatSymbol)
			.expect("valid NFA application");
		// The direct path keeps projected EPSILON transitions; the composer places them differently.
		let mut direct_language = direct.aut;
		let mut fallback_language = fallback.aut;
		direct_language.remove_epsilon(EPSILON);
		fallback_language.remove_epsilon(EPSILON);
		assert!(crate::ops::inclusion::are_equivalent(
			&direct_language,
			&fallback_language,
		));
	}
}
