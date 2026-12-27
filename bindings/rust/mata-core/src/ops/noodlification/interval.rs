use std::rc::Rc;

use crate::nfaintv::{AlphabetPartition, Delta, Interval, NfaIntv};
use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::nft_compose::CompositionMode;
use crate::ops::nft_composition::CompositionNormalization;
use crate::ops::product::ProductFinalStateCondition;
use crate::ops::reduce::ReductionDirection;
use crate::ops::{nfaintv, nftintv};
use crate::{EPSILON, JumpMode, Level, Levels, SmallStateSet, SparseSet, State, Symbol};

use super::enumerator::{Enumerator, Mode};
use super::equation::{both_sides_product, concatenate_shared, left_side_product, unify_shared};
use super::transducer::{
	INPUT_DELIMITER, OUTPUT_DELIMITER, TransducerElements, TransducerSegment, collapse_delimiters,
};
use super::{
	EquationReduction, Noodle, NoodleOrder, NoodleSegment, NoodleWithEpsilonsCounter,
	SegmentAutomaton, SharedOperand, TransducerNoodle, TransducerNoodlificationError,
	noodlify_lazy, noodlify_mult_eps_lazy, renamed_levels,
};

fn reduce_interval_simulation(
	aut: &NfaIntv,
	direction: ReductionDirection,
) -> (NfaIntv, Vec<State>) {
	let partition = AlphabetPartition::new(&[aut], &[]);
	let explicit = partition.to_nfa(aut);
	let (reduced, renaming) = crate::ops::reduce::reduce_simulation(&explicit, direction);
	let map = (0..explicit.num_states() as State)
		.map(|state| renaming.get(state).unwrap_or(State::MAX))
		.collect();
	(partition.from_nfa(&reduced), map)
}

fn reduce_interval_bisimulation(aut: &NfaIntv) -> NfaIntv {
	let partition = AlphabetPartition::new(&[aut], &[]);
	let reduced = crate::ops::simulation::reduce_bisimulation(partition.to_nfa(aut));
	partition.from_nfa(&reduced)
}

fn minimize_interval(dfa: &NfaIntv) -> Option<NfaIntv> {
	let partition = AlphabetPartition::new(&[dfa], &[]);
	let explicit = partition.to_nfa(dfa);
	let minimal = crate::ops::minimize::minimize_hopcroft(&explicit).ok()?;
	Some(partition.from_nfa(&minimal))
}

impl SegmentAutomaton for NfaIntv {
	fn initial(&self) -> &SparseSet {
		&self.initial
	}
	fn final_(&self) -> &SparseSet {
		&self.final_
	}
	fn num_states(&self) -> usize {
		self.num_states()
	}
	fn num_posts(&self) -> usize {
		self.delta.num_states()
	}
	fn with_endpoints(num_posts: usize, initial: SparseSet, final_: SparseSet) -> Self {
		Self {
			delta: Delta::with_states(num_posts),
			initial,
			final_,
		}
	}
	fn for_each_post(&self, state: State, mut visit: impl FnMut(Symbol, Symbol, &[State])) {
		for entry in self.delta.state_post(state).entries() {
			visit(
				entry.interval.lo,
				entry.interval.hi,
				entry.targets.as_slice(),
			);
		}
	}
	fn append_post(&mut self, state: State, lo: Symbol, hi: Symbol, targets: &[State]) {
		if !targets.is_empty() {
			self.delta
				.mutable_post(state)
				.append(Interval::new(lo, hi), SmallStateSet::from_sorted(targets));
		}
	}
	fn append_shifted(&mut self, other: &Self, offset: State) {
		self.delta.append_shifted(&other.delta, offset);
	}
	fn grow_to(&mut self, num_states: usize) {
		self.delta.grow_to(num_states);
	}
	fn post_is_empty(&self, state: State) -> bool {
		self.delta.state_post(state).is_empty()
	}
	fn add_edge(&mut self, source: State, lo: Symbol, hi: Symbol, target: State) {
		self.delta.add(source, Interval::new(lo, hi), target);
	}
	fn remove_edge(&mut self, source: State, symbol: Symbol, target: State) {
		self.delta
			.remove(source, Interval::new(symbol, symbol), target);
	}
	fn trim(&mut self) {
		self.trim();
	}
	fn trim_between(
		&self,
		initial: Option<&SparseSet>,
		final_: Option<&SparseSet>,
	) -> (Self, Vec<State>) {
		self.trim_between(initial, final_)
	}
	fn unify_initial(&mut self) {
		self.unify_initial(false);
	}
	fn unify_final(&mut self) {
		self.unify_final(false);
	}
	fn is_lang_empty(&self) -> bool {
		self.is_lang_empty()
	}
	fn intersection(&self, rhs: &Self, first_epsilon: Symbol) -> Self {
		nfaintv::product(self, rhs, ProductFinalStateCondition::And, first_epsilon)
	}
	fn reduce_segment(
		&self,
		levels: &[Level],
		direction: ReductionDirection,
	) -> (Self, Vec<State>, Vec<Level>) {
		if levels.is_empty() {
			let (aut, renaming) = reduce_interval_simulation(self, direction);
			return (aut, renaming, Vec::new());
		}
		let (nft, renaming) =
			nftintv::reduce::reduce_with_renaming(&with_levels(self.clone(), 2, levels.to_vec()));
		let (aut, levels) = per_level_nfa(nft);
		(aut, renaming, levels)
	}
}

fn with_levels(aut: NfaIntv, num_levels: usize, levels: Vec<Level>) -> NftIntv {
	NftIntv {
		delta: aut.delta,
		initial: aut.initial,
		final_: aut.final_,
		levels: Levels { levels, num_levels },
	}
}

fn one_level(aut: NfaIntv) -> NftIntv {
	let levels = vec![0; aut.num_states()];
	with_levels(aut, 1, levels)
}

fn per_level_nfa(nft: NftIntv) -> (NfaIntv, Vec<Level>) {
	let aut = NfaIntv {
		delta: nft.delta,
		initial: nft.initial,
		final_: nft.final_,
	};
	let mut levels = nft.levels.levels;
	levels.resize(aut.num_states(), 0);
	(aut, levels)
}

fn minimal_if_smaller(aut: &NfaIntv) -> Option<NfaIntv> {
	let states = aut.num_states();
	if states < 64 {
		return None;
	}
	let mut trimmed = aut.clone();
	trimmed.trim();
	let mut budget = 8 * states;
	let mut completed = true;
	let mut dfa =
		nfaintv::determinize_classical_with_callback(&trimmed, None, |_, state, subset| {
			completed = (state as usize) < states && subset.len() <= budget;
			if completed {
				budget -= subset.len();
			}
			completed
		});
	if !completed {
		return None;
	}
	dfa.trim();
	let minimal = minimize_interval(&dfa).expect("the subset construction is deterministic");
	(minimal.num_states() < states).then_some(minimal)
}

fn compact_operands(parts: &[SharedOperand<NfaIntv>]) -> Vec<SharedOperand<NfaIntv>> {
	parts
		.iter()
		.map(|operand| {
			minimal_if_smaller(&operand.borrow())
				.map_or_else(|| Rc::clone(operand), |aut| Rc::new(aut.into()))
		})
		.collect()
}

/// Noodlify an interval equation with a single right-hand automaton, unifying the left endpoints in place.
pub fn noodlify_for_equation_intv(
	lhs: &mut [&mut NfaIntv],
	rhs: &NfaIntv,
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<Noodle<NfaIntv>> {
	noodlify_for_equation_intv_lazy(lhs, rhs, include_empty, reduction, NoodleOrder::Forward)
		.collect()
}

/// Lazy version of [`noodlify_for_equation_intv`].
pub fn noodlify_for_equation_intv_lazy(
	lhs: &mut [&mut NfaIntv],
	rhs: &NfaIntv,
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = Noodle<NfaIntv>> + use<> {
	left_side_product(lhs, rhs, true, reduction)
		.into_iter()
		.flat_map(move |aut| noodlify_lazy(aut, EPSILON, include_empty, order))
}

/// Noodlify an interval equation with sequences on both sides. A smaller DFA, when found within the operand budget,
/// replaces that operand for the product; the operands that are not replaced are unified in place.
pub fn noodlify_for_equation_intv_mult_eps(
	lhs: &[SharedOperand<NfaIntv>],
	rhs: &[SharedOperand<NfaIntv>],
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<NoodleWithEpsilonsCounter<NfaIntv>> {
	noodlify_for_equation_intv_mult_eps_lazy(
		lhs,
		rhs,
		include_empty,
		reduction,
		NoodleOrder::Forward,
	)
	.collect()
}

/// Lazy version of [`noodlify_for_equation_intv_mult_eps`]; counters are ordered as `(left, right)`.
pub fn noodlify_for_equation_intv_mult_eps_lazy(
	lhs: &[SharedOperand<NfaIntv>],
	rhs: &[SharedOperand<NfaIntv>],
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = NoodleWithEpsilonsCounter<NfaIntv>> + use<> {
	let product = if lhs.is_empty() || rhs.is_empty() {
		None
	} else {
		both_sides_product(&compact_operands(lhs), &compact_operands(rhs), reduction)
	};
	product.into_iter().flat_map(move |aut| {
		noodlify_mult_eps_lazy(aut, [EPSILON, EPSILON - 1].into(), include_empty, order)
	})
}

/// Heuristic sufficient condition for a homomorphic two-level interval transducer.
#[must_use]
pub fn is_nft_intv_homomorphic(nft: &NftIntv) -> bool {
	if nft.levels.num_levels != 2
		|| nft.initial.len() != 1
		|| nft.initial.as_slice() != nft.final_.as_slice()
	{
		return false;
	}
	let initial = nft.initial.as_slice()[0];
	(0..nft.num_states() as State).all(|state| {
		state == initial
			|| nft.levels.get(state) != 0
			|| nft
				.delta
				.state_post(state)
				.entries()
				.iter()
				.all(|entry| entry.interval.lo == EPSILON)
	})
}

fn compose_keeping(
	lhs: &NftIntv,
	rhs: &NftIntv,
	rhs_sync_level: Level,
	normalization: CompositionNormalization,
) -> Result<NftIntv, TransducerNoodlificationError> {
	let mode = if lhs.contains_jump_transitions() || rhs.contains_jump_transitions() {
		JumpMode::RepeatSymbol
	} else {
		JumpMode::NoJump
	};
	if mode == JumpMode::RepeatSymbol
		&& let Some(result) = nftintv::composition::compose_identity_jumps(
			lhs,
			rhs,
			0,
			rhs_sync_level,
			false,
			normalization,
		)? {
		return Ok(result);
	}
	Ok(nftintv::composition::compose(
		lhs,
		rhs,
		&[0],
		&[rhs_sync_level],
		false,
		mode,
		CompositionMode::Auto,
		normalization,
	)?)
}

fn delimiter_loops(nft: &mut NftIntv, symbol: Symbol) {
	let as_jump = nft.levels.num_levels == 1 || nft.contains_jump_transitions();
	let label = Interval::new(symbol, symbol);
	for state in 0..nft.num_states() as State {
		if nft.levels.get(state) != 0 {
			continue;
		}
		if as_jump {
			nft.add_transition(state, label, state);
		} else {
			let middle = nft.add_state_with_level(1);
			nft.add_transition(state, label, middle);
			nft.add_transition(middle, label, state);
		}
	}
}

fn epsilon_targets(delta: &Delta, state: State) -> Option<&[State]> {
	delta
		.state_post(state)
		.entries()
		.last()
		.filter(|entry| entry.interval.lo == EPSILON)
		.map(|entry| entry.targets.as_slice())
}

/// Close (epsilon, epsilon) rounds without deleting a middle state's other rounds.
fn remove_epsilon_rounds(nft: &mut NftIntv) {
	let states = nft.num_states();
	let has_round = (0..states as State).any(|state| {
		nft.levels.get(state) == 0
			&& epsilon_targets(&nft.delta, state)
				.unwrap_or_default()
				.iter()
				.any(|&target| {
					nft.levels.get(target) == 0
						|| epsilon_targets(&nft.delta, target)
							.is_some_and(|targets| !targets.is_empty())
				})
	});
	if !has_round {
		return;
	}
	let mut rounds = vec![Vec::new(); states];
	let epsilon = Interval::new(EPSILON, EPSILON);
	for state in 0..states as State {
		if nft.levels.get(state) != 0 {
			continue;
		}
		for &target in epsilon_targets(&nft.delta, state).unwrap_or_default() {
			if nft.levels.get(target) == 0 {
				rounds[state as usize].push(target);
			} else {
				rounds[state as usize]
					.extend_from_slice(epsilon_targets(&nft.delta, target).unwrap_or_default());
			}
		}
	}
	let mut middle_copies = vec![None; states];
	for state in 0..states as State {
		let post = nft.delta.state_post(state);
		if nft.levels.get(state) == 0 || epsilon_targets(&nft.delta, state).is_none() {
			continue;
		}
		// An epsilon entry with no ordinary successor is not needed by epsilon-starting nonempty rounds.
		if post.entries().len() > 1 {
			let copy = nft.add_state_with_level(1);
			let ordinary = nft.delta.state_post(state).entries().len() - 1;
			for index in 0..ordinary {
				let entry = nft.delta.state_post(state).entries()[index].clone();
				nft.delta
					.mutable_post(copy)
					.append(entry.interval, entry.targets);
			}
			middle_copies[state as usize] = Some(copy);
		}
	}
	let mut delta = Delta::with_states(nft.num_states());
	let mut finals = nft.final_.clone();
	let mut closure = Vec::new();
	let mut seen = vec![false; states];
	for state in 0..nft.num_states() as State {
		if nft.levels.get(state) != 0 {
			*delta.mutable_post(state) = nft.delta.state_post(state).clone();
			continue;
		}
		closure.push(state);
		seen[state as usize] = true;
		let mut cursor = 0;
		while let Some(&member) = closure.get(cursor) {
			cursor += 1;
			for &target in &rounds[member as usize] {
				if !std::mem::replace(&mut seen[target as usize], true) {
					closure.push(target);
				}
			}
			if nft.final_.contains(member) {
				finals.insert(state);
			}
			for entry in nft.delta.state_post(member).entries() {
				for &target in &entry.targets {
					let maybe = if entry.interval != epsilon {
						Some(target)
					} else if nft.levels.get(target) == 0 {
						None
					} else if epsilon_targets(&nft.delta, target).is_none() {
						Some(target)
					} else {
						middle_copies[target as usize]
					};
					if let Some(target) = maybe {
						delta.add(state, entry.interval, target);
					}
				}
			}
		}
		for member in closure.drain(..) {
			seen[member as usize] = false;
		}
	}
	nft.delta = delta;
	nft.final_ = finals;
}

fn transducer_product(
	nft: &NftIntv,
	input: &[SharedOperand<NfaIntv>],
	output: &[SharedOperand<NfaIntv>],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
) -> Result<Option<(NfaIntv, Vec<Level>)>, TransducerNoodlificationError> {
	if input.is_empty() || output.is_empty() {
		return Ok(None);
	}
	if nft.levels.num_levels != 2 {
		return Err(
			InvalidLevels("Transducer noodlification requires two levels.".to_owned()).into(),
		);
	}
	let input = compact_operands(input);
	let output = compact_operands(output);
	unify_shared(&input, &output);
	let mut intersection = if use_homomorphic_heuristic && is_nft_intv_homomorphic(nft) {
		let compose_part = |part: &SharedOperand<NfaIntv>| {
			compose_keeping(
				&one_level(part.borrow().clone()),
				nft,
				0,
				CompositionNormalization::Auto,
			)
		};
		let mut product = compose_part(&input[0])?;
		for part in &input[1..] {
			product = nftintv::structural::concatenate_eps(
				&product,
				&compose_part(part)?,
				INPUT_DELIMITER,
				true,
			);
		}
		product
	} else {
		let mut with_loops = nft.clone();
		delimiter_loops(&mut with_loops, INPUT_DELIMITER);
		let lhs = one_level(concatenate_shared(&input, INPUT_DELIMITER));
		compose_keeping(&lhs, &with_loops, 0, CompositionNormalization::Trim)?
	};
	intersection.trim();
	if intersection.final_.is_empty() {
		return Ok(None);
	}
	let mut rhs = one_level(concatenate_shared(&output, OUTPUT_DELIMITER));
	delimiter_loops(&mut rhs, INPUT_DELIMITER);
	delimiter_loops(&mut intersection, OUTPUT_DELIMITER);
	intersection = compose_keeping(&rhs, &intersection, 1, CompositionNormalization::Trim)?;
	if intersection.final_.is_empty() {
		return Ok(None);
	}
	if reduce_intersection {
		if intersection.contains_jump_transitions() {
			remove_epsilon_rounds(&mut intersection);
		}
		intersection = nftintv::structural::remove_epsilon(&intersection, EPSILON);
		intersection.trim();
		intersection = nftintv::reduce::reduce(&intersection);
		intersection.trim();
	}
	let (aut, levels) = per_level_nfa(intersection);
	Ok(Some((collapse_delimiters(aut, &levels), levels)))
}

fn reduce_projection(transducer: &NftIntv, tape: Level) -> NfaIntv {
	let mut aut = NfaIntv::with_endpoints(
		transducer.num_states(),
		transducer.initial.clone(),
		transducer.final_.clone(),
	);
	let mut epsilon = false;
	for source in 0..transducer.num_states() as State {
		if transducer.levels.get(source) != 0 {
			continue;
		}
		for first in transducer.delta.state_post(source).entries() {
			for &target in &first.targets {
				if transducer.levels.get(target) == 0 {
					epsilon |= first.interval.lo == EPSILON;
					aut.delta.add(source, first.interval, target);
					continue;
				}
				for second in transducer.delta.state_post(target).entries() {
					let label = if tape == 0 {
						first.interval
					} else {
						second.interval
					};
					epsilon |= label.lo == EPSILON;
					for &target in &second.targets {
						aut.delta.add(source, label, target);
					}
				}
			}
		}
	}
	aut.trim();
	if epsilon {
		// Treat epsilon as a label in the quotient to shrink the input to epsilon removal.
		aut = nfaintv::remove_epsilon(&reduce_interval_bisimulation(&aut), EPSILON);
	}
	minimal_if_smaller(&aut).unwrap_or_else(|| reduce_interval_bisimulation(&aut))
}

fn transducer_segment(segment: &NoodleSegment<NfaIntv>) -> TransducerSegment<NfaIntv, NftIntv> {
	let (aut, renaming) = segment
		.automaton
		.trim_between(Some(&[segment.initial].into_iter().collect()), None);
	let levels = renamed_levels(&segment.levels, &renaming, aut.num_states());
	let transducer = with_levels(aut, 2, levels);
	let input_aut = reduce_projection(&transducer, 0);
	let output_aut = reduce_projection(&transducer, 1);
	TransducerSegment {
		transducer: transducer.into(),
		input_aut: input_aut.into(),
		output_aut: output_aut.into(),
	}
}

/// Noodlify a two-level interval transducer without expanding copy jumps.
///
/// # Errors
/// If composition rejects an operand or the input transducer does not have two levels.
pub fn noodlify_for_transducer_intv(
	nft: &NftIntv,
	input: &[SharedOperand<NfaIntv>],
	output: &[SharedOperand<NfaIntv>],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
) -> Result<Vec<TransducerNoodle<NfaIntv, NftIntv>>, TransducerNoodlificationError> {
	Ok(noodlify_for_transducer_intv_lazy(
		nft,
		input,
		output,
		reduce_intersection,
		use_homomorphic_heuristic,
		NoodleOrder::Forward,
	)?
	.collect())
}

/// Lazy version of [`noodlify_for_transducer_intv`].
///
/// # Errors
/// If composition rejects an operand or the input transducer does not have two levels.
pub fn noodlify_for_transducer_intv_lazy(
	nft: &NftIntv,
	input: &[SharedOperand<NfaIntv>],
	output: &[SharedOperand<NfaIntv>],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
	order: NoodleOrder,
) -> Result<
	impl Iterator<Item = TransducerNoodle<NfaIntv, NftIntv>> + use<>,
	TransducerNoodlificationError,
> {
	let product = transducer_product(
		nft,
		input,
		output,
		reduce_intersection,
		use_homomorphic_heuristic,
	)?;
	let mut elements = TransducerElements::new();
	Ok(product
		.into_iter()
		.flat_map(move |(aut, levels)| {
			Enumerator::new(
				&aut,
				&[INPUT_DELIMITER, OUTPUT_DELIMITER].into(),
				false,
				order,
				Mode::Multiple,
				levels,
			)
		})
		.map(move |noodle| {
			let result = elements.make(noodle, |segment| {
				Ok::<_, std::convert::Infallible>(transducer_segment(segment))
			});
			match result {
				Ok(output) => output,
				Err(never) => match never {},
			}
		}))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn interval_projection_removes_epsilon_without_expanding_wide_labels() {
		let mut transducer = NftIntv::with_states(5, 2);
		transducer.initial.insert(0);
		transducer.final_.insert(4);
		transducer.levels.set(1, 1);
		transducer.levels.set(3, 1);
		let wide = Interval::new(100, 1_000_000);
		transducer.add_transition(0, Interval::new(EPSILON, EPSILON), 1);
		transducer.add_transition(1, Interval::new(7, 7), 2);
		transducer.add_transition(2, wide, 3);
		transducer.add_transition(3, Interval::new(8, 8), 4);

		let input = reduce_projection(&transducer, 0);
		assert!(input.is_in_lang(&[100], false));
		assert!(input.is_in_lang(&[1_000_000], false));
		assert!(!input.is_in_lang(&[99], false));
		assert!(!input.is_in_lang(&[1_000_001], false));
		assert!(!input.is_in_lang(&[], true));

		let output = reduce_projection(&transducer, 1);
		assert!(output.is_in_lang(&[7, 8], false));
		assert!(!output.is_in_lang(&[8], true));
		assert!(!output.is_in_lang(&[8, 7], true));
	}
}
