use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use crate::nft::InvalidLevels;
use crate::ops::nft_compose::{CompositionMode, compose};
use crate::ops::nft_composition::{CompositionNormalization, InvalidComposition};
use crate::ops::{nft_builder, nft_projection, nft_reduce, nft_structural, simulation};
use crate::{EPSILON, JumpMode, Level, Nfa, Nft, State, Symbol, delta::Transition};

use super::enumerator::{Enumerator, Mode};
use super::equation::{SharedOperand, concatenate_shared, unify_shared};
use super::{
	NoodleOrder, NoodleSegment, NoodleWithEpsilonsCounter, SegmentAutomaton,
	segmentation::split_by_epsilons,
};

pub(super) const INPUT_DELIMITER: Symbol = EPSILON - 2;
pub(super) const OUTPUT_DELIMITER: Symbol = EPSILON - 3;

/// The relation and two tape projections of a transducer segment.
#[derive(Debug)]
pub struct TransducerSegment<A = Nfa, T = Nft> {
	/// The transducer, with both tapes kept.
	pub transducer: Arc<T>,
	/// The reduced language of the input tape.
	pub input_aut: Arc<A>,
	/// The reduced language of the output tape.
	pub output_aut: Arc<A>,
}

/// A transducer segment with the indices of its input and output operands.
#[derive(Clone, Debug)]
pub struct TransducerNoodleElement<A = Nfa, T = Nft> {
	/// The transducer, shared by every live element of the same segment.
	pub transducer: Arc<T>,
	/// The input projection, sharing the segment's lifetime with the other two automata.
	pub input_aut: Arc<A>,
	/// The input operand index.
	pub input_index: u32,
	/// The output projection.
	pub output_aut: Arc<A>,
	/// The output operand index.
	pub output_index: u32,
}

/// One noodle of a transducer constrained by sequences of input and output automata.
pub type TransducerNoodle<A = Nfa, T = Nft> = Vec<TransducerNoodleElement<A, T>>;

/// An error either composing the transducer product or restoring its segment levels.
#[derive(Debug)]
pub enum TransducerNoodlificationError {
	/// The composition engine rejected an operand.
	Composition(InvalidComposition),
	/// The input or segment has incompatible levels.
	Levels(InvalidLevels),
}

impl std::fmt::Display for TransducerNoodlificationError {
	fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Composition(err) => std::fmt::Display::fmt(err, out),
			Self::Levels(err) => std::fmt::Display::fmt(err, out),
		}
	}
}
impl std::error::Error for TransducerNoodlificationError {}
impl From<InvalidComposition> for TransducerNoodlificationError {
	fn from(err: InvalidComposition) -> Self {
		Self::Composition(err)
	}
}
impl From<InvalidLevels> for TransducerNoodlificationError {
	fn from(err: InvalidLevels) -> Self {
		Self::Levels(err)
	}
}

/// Heuristic sufficient condition for a homomorphic two-level transducer.
#[must_use]
pub fn is_nft_homomorphic(nft: &Nft) -> bool {
	if nft.levels.num_levels != 2 {
		return false;
	}
	let [initial] = nft.aut.initial.as_slice() else {
		return false;
	};
	if nft.aut.final_.as_slice() != [*initial] {
		return false;
	}
	for state in 0..nft.num_states() as State {
		if nft.levels.get(state) == 0 {
			for post in nft.aut.delta.state_post(state).iter() {
				if post.symbol != EPSILON && state != *initial {
					return false;
				}
			}
		}
	}
	true
}

pub(super) fn collapse_delimiters<A: SegmentAutomaton>(mut aut: A, levels: &[Level]) -> A {
	let delimiters = [INPUT_DELIMITER, OUTPUT_DELIMITER].into();
	let mut middle_in: BTreeMap<State, Vec<Transition>> = BTreeMap::new();
	let mut middle_out: BTreeMap<State, Vec<Transition>> = BTreeMap::new();
	for source in 0..aut.num_posts() as State {
		aut.for_each_post(source, |lo, hi, targets| {
			if hi < OUTPUT_DELIMITER || lo > INPUT_DELIMITER {
				return;
			}
			for (symbol, _, epsilon) in split_by_epsilons(lo, hi, &delimiters) {
				if !epsilon {
					continue;
				}
				for &target in targets {
					let edge = Transition {
						source,
						symbol,
						target,
					};
					if levels[source as usize] != 0 {
						middle_out.entry(source).or_default().push(edge);
					} else if levels[target as usize] != 0 {
						middle_in.entry(target).or_default().push(edge);
					}
				}
			}
		});
	}
	for (middle, incoming) in &middle_in {
		for first in incoming {
			for second in &middle_out[middle] {
				debug_assert_eq!(first.symbol, second.symbol);
				aut.add_edge(first.source, first.symbol, first.symbol, second.target);
			}
		}
	}
	for edge in middle_in.values().chain(middle_out.values()).flatten() {
		aut.remove_edge(edge.source, edge.symbol, edge.target);
	}
	aut
}

fn compose_keeping(
	lhs: &Nft,
	rhs: &Nft,
	rhs_sync_level: Level,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	compose(
		lhs,
		rhs,
		&[0],
		&[rhs_sync_level],
		false,
		JumpMode::NoJump,
		CompositionMode::Auto,
		normalization,
	)
}

fn add_delimiter_loops(nft: &mut Nft, symbol: Symbol) {
	let word = vec![symbol; nft.levels.num_levels];
	for state in 0..nft.num_states() as State {
		if nft.levels.get(state) == 0 {
			nft.insert_word(state, &word, state)
				.expect("source and target are on the same level");
		}
	}
}

fn transducer_product(
	nft: &Nft,
	input: &[SharedOperand],
	output: &[SharedOperand],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
) -> Result<Option<Nfa>, TransducerNoodlificationError> {
	if input.is_empty() || output.is_empty() {
		return Ok(None);
	}
	if nft.levels.num_levels != 2 {
		return Err(
			InvalidLevels("Transducer noodlification requires two levels.".to_owned()).into(),
		);
	}
	unify_shared(input, output);
	let mut intersection = if use_homomorphic_heuristic && is_nft_homomorphic(nft) {
		let compose_part = |part: &SharedOperand| {
			compose_keeping(
				&Nft::from_nfa(part.borrow().clone(), 1, 0),
				nft,
				0,
				CompositionNormalization::Auto,
			)
		};
		let mut product = compose_part(&input[0])?;
		for part in &input[1..] {
			product = nft_structural::concatenate_eps_move(
				product,
				compose_part(part)?,
				INPUT_DELIMITER,
				true,
			);
		}
		product
	} else {
		let mut with_loops = nft.clone();
		add_delimiter_loops(&mut with_loops, INPUT_DELIMITER);
		let lhs = Nft::from_nfa(concatenate_shared(input, INPUT_DELIMITER), 1, 0);
		compose_keeping(&lhs, &with_loops, 0, CompositionNormalization::Trim)?
	};
	intersection.trim();
	if intersection.aut.final_.is_empty() {
		return Ok(None);
	}
	let mut rhs = Nft::from_nfa(concatenate_shared(output, OUTPUT_DELIMITER), 1, 0);
	add_delimiter_loops(&mut rhs, INPUT_DELIMITER);
	add_delimiter_loops(&mut intersection, OUTPUT_DELIMITER);
	intersection = compose_keeping(&rhs, &intersection, 1, CompositionNormalization::Trim)?;
	if intersection.aut.final_.is_empty() {
		return Ok(None);
	}
	debug_assert!(!intersection.contains_jump_transitions());
	if reduce_intersection {
		intersection.remove_epsilon(EPSILON);
		intersection.trim();
		intersection = nft_reduce::reduce(&intersection);
		intersection.trim();
	}
	let Nft { aut, levels } = intersection;
	let mut levels = levels.levels;
	levels.resize(aut.num_states(), 0);
	Ok(Some(collapse_delimiters(aut, &levels)))
}

pub(super) struct TransducerElements<A, T> {
	elements: HashMap<(usize, State), Weak<TransducerSegment<A, T>>>,
}

impl<A, T> TransducerElements<A, T> {
	pub(super) fn new() -> Self {
		Self {
			elements: HashMap::new(),
		}
	}

	pub(super) fn make<E>(
		&mut self,
		noodle: NoodleWithEpsilonsCounter<A>,
		make: impl Fn(&NoodleSegment<A>) -> Result<TransducerSegment<A, T>, E>,
	) -> Result<TransducerNoodle<A, T>, E> {
		noodle
			.into_iter()
			.map(|(segment, indices)| {
				let key = (Arc::as_ptr(&segment.automaton) as usize, segment.initial);
				let cached = self.elements.entry(key).or_default();
				let segment = if let Some(shared) = cached.upgrade() {
					shared
				} else {
					let shared = Arc::new(make(&segment)?);
					*cached = Arc::downgrade(&shared);
					shared
				};
				Ok(TransducerNoodleElement {
					transducer: Arc::clone(&segment.transducer),
					input_aut: Arc::clone(&segment.input_aut),
					input_index: indices[0],
					output_aut: Arc::clone(&segment.output_aut),
					output_index: indices[1],
				})
			})
			.collect()
	}
}

fn transducer_segment(
	segment: &NoodleSegment,
) -> Result<TransducerSegment, TransducerNoodlificationError> {
	let transducer = nft_builder::from_nfa_with_levels_advancing(segment.to_nfa(), 2)?;
	let projection = |level| {
		let mut aut = nft_projection::project_to(&transducer, &[level], JumpMode::RepeatSymbol)
			.expect("projection keeps exactly one tape")
			.aut;
		aut.remove_epsilon(EPSILON);
		simulation::reduce_bisimulation(aut)
	};
	let input_aut = projection(0);
	let output_aut = projection(1);
	Ok(TransducerSegment {
		transducer: transducer.into(),
		input_aut: input_aut.into(),
		output_aut: output_aut.into(),
	})
}

/// Noodlify a transducer constrained by input and output automata, unifying their endpoints in place.
///
/// # Errors
/// If composition rejects an operand or a segment cannot be represented on two levels.
pub fn noodlify_for_transducer(
	nft: &Nft,
	input: &[SharedOperand],
	output: &[SharedOperand],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
) -> Result<Vec<TransducerNoodle>, TransducerNoodlificationError> {
	noodlify_for_transducer_lazy(
		nft,
		input,
		output,
		reduce_intersection,
		use_homomorphic_heuristic,
		NoodleOrder::Forward,
	)?
	.collect()
}

/// Lazy version of [`noodlify_for_transducer`]. The product is constructed before the first pull.
///
/// # Errors
/// If composition rejects an operand. The iterator reports errors when reconstructing segment levels.
pub fn noodlify_for_transducer_lazy(
	nft: &Nft,
	input: &[SharedOperand],
	output: &[SharedOperand],
	reduce_intersection: bool,
	use_homomorphic_heuristic: bool,
	order: NoodleOrder,
) -> Result<
	impl Iterator<Item = Result<TransducerNoodle, TransducerNoodlificationError>> + use<>,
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
		.flat_map(move |aut| {
			Enumerator::new(
				&aut,
				&[INPUT_DELIMITER, OUTPUT_DELIMITER].into(),
				false,
				order,
				Mode::Multiple,
				Vec::new(),
			)
		})
		.map(move |noodle| elements.make(noodle, transducer_segment)))
}
