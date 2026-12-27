//! Segmentation and noodlification of explicit and interval automata.

mod enumerator;
mod equation;
mod interval;
mod segmentation;
mod shuffle;
mod transducer;
mod trimmer;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::ops::product;
use crate::ops::reduce::{ReductionDirection, reduce_simulation};
use crate::{Delta, Level, Nfa, SmallStateSet, SparseSet, State, Symbol, SymbolPost};

use enumerator::{Enumerator, Mode};
pub use equation::{
	EquationReduction, SharedOperand, noodlify_for_equation, noodlify_for_equation_lazy,
	noodlify_for_equation_mult_eps, noodlify_for_equation_mult_eps_lazy, noodlify_for_equation_ptr,
	noodlify_for_equation_ptr_lazy, noodlify_for_equation_raw, noodlify_for_equation_raw_lazy,
};
pub use interval::{
	is_nft_intv_homomorphic, noodlify_for_equation_intv, noodlify_for_equation_intv_lazy,
	noodlify_for_equation_intv_mult_eps, noodlify_for_equation_intv_mult_eps_lazy,
	noodlify_for_transducer_intv, noodlify_for_transducer_intv_lazy,
};
pub use segmentation::{
	EpsilonDepthTransitionMap, EpsilonDepthTransitions, Segmentation, VisitedEpsMap,
	VisitedEpsilonsCounterMap, VisitedEpsilonsCounterVector, process_eps_map,
};
pub use transducer::{
	TransducerNoodle, TransducerNoodleElement, TransducerNoodlificationError, TransducerSegment,
	is_nft_homomorphic, noodlify_for_transducer, noodlify_for_transducer_lazy,
};

/// Noodle enumeration order. The size and random orders rank the children of each search node, not whole noodles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoodleOrder {
	/// The order of eager noodlification.
	#[default]
	Forward,
	/// The reverse order (duplicates are suppressed where first encountered).
	Reverse,
	/// Choose the candidate with the fewest reachable states first; break ties in forward order.
	SmallestFirst,
	/// Choose the candidate with the most reachable states first; break ties in forward order.
	LargestFirst,
	/// Shuffle each node's candidates using `mt19937_64` with the supplied seed.
	Random(u64),
}

/// One noodle segment, with the reduced automaton shared among all pairs ending in the same original state.
#[derive(Clone, Debug)]
pub struct NoodleSegment<A = Nfa> {
	/// Each segment uses its own `initial`, not this automaton's set of initial states.
	pub automaton: Arc<A>,
	/// The entry state of this segment in `automaton`.
	pub initial: State,
	levels: Arc<[Level]>,
}

impl<A> PartialEq for NoodleSegment<A> {
	fn eq(&self, rhs: &Self) -> bool {
		self.initial == rhs.initial && Arc::ptr_eq(&self.automaton, &rhs.automaton)
	}
}

impl<A> Eq for NoodleSegment<A> {}

impl<A> NoodleSegment<A> {
	/// Create a segment over an already shared reduced automaton.
	#[must_use]
	pub fn new(automaton: Arc<A>, initial: State) -> Self {
		Self {
			automaton,
			initial,
			levels: Arc::<[Level]>::from([]),
		}
	}
}

impl<A: SegmentAutomaton> NoodleSegment<A> {
	pub(super) fn with_levels(automaton: A, initial: State, levels: Vec<Level>) -> Self {
		Self {
			automaton: Arc::new(automaton),
			initial,
			levels: levels.into(),
		}
	}

	/// The segment as a standalone automaton, trimmed to its own initial state.
	#[must_use]
	pub fn to_nfa(&self) -> A {
		self.automaton
			.trim_between(Some(&[self.initial].into_iter().collect()), None)
			.0
	}

	/// Whether the segment accepts exactly the empty word.
	#[must_use]
	pub fn is_epsilon_only(&self) -> bool {
		self.automaton.final_().contains(self.initial) && self.automaton.post_is_empty(self.initial)
	}
}

/// A sequence of segments linked by one delimiter per boundary.
pub type Noodle<A = Nfa> = Vec<NoodleSegment<A>>;
/// One noodle segment with the delimiter counters at its start.
pub type SegmentWithEpsilonsCounter<A = Nfa> = (NoodleSegment<A>, VisitedEpsilonsCounterVector);
/// A noodle annotated with the delimiter counters in descending symbol order.
pub type NoodleWithEpsilonsCounter<A = Nfa> = Vec<SegmentWithEpsilonsCounter<A>>;

/// Build the segments indexed by `(original initial, original final)`. Use `unused_state` for the whole initial
/// set of the first segment and the whole final set of the last. Segments with the same final state share storage.
pub fn segs_one_initial_final<A: SegmentAutomaton>(
	segments: &[A],
	include_empty: bool,
	unused_state: State,
	out: &mut BTreeMap<(State, State), NoodleSegment<A>>,
) {
	let mut empty = None;
	for (depth, aut) in segments.iter().enumerate() {
		let first = depth == 0;
		let last = !first && depth + 1 == segments.len();
		let finals = if last {
			std::slice::from_ref(&unused_state)
		} else {
			aut.final_().as_slice()
		};
		let mut trimmer = None;
		for &fin in finals {
			let part =
				enumerator::build_part(aut, &[], first, (!last).then_some(fin), &mut trimmer);
			let inits = if first {
				std::slice::from_ref(&unused_state)
			} else {
				aut.initial().as_slice()
			};
			for (&init, state) in inits.iter().zip(part.states) {
				if let Some(mut segment) = part.segment.clone().filter(|_| state != State::MAX) {
					segment.initial = state;
					out.insert((init, fin), segment);
				} else if include_empty {
					out.insert(
						(init, fin),
						empty.get_or_insert_with(empty_segment::<A>).clone(),
					);
				}
			}
		}
	}
}

/// Noodlify a segment automaton, keeping its epsilon-only segments.
#[must_use]
pub fn noodlify<A: SegmentAutomaton>(
	aut: &A,
	epsilon: Symbol,
	include_empty: bool,
) -> Vec<Noodle<A>> {
	let mut enumerator = Enumerator::new(
		aut,
		&[epsilon].into(),
		include_empty,
		NoodleOrder::Forward,
		Mode::Single,
		Vec::new(),
	);
	std::iter::from_fn(move || enumerator.next_segments()).collect()
}

/// Enumerate single-delimiter noodles on demand without building subsequent noodles. The iterator owns `aut`.
pub fn noodlify_lazy<A: SegmentAutomaton>(
	aut: A,
	epsilon: Symbol,
	include_empty: bool,
	order: NoodleOrder,
) -> impl Iterator<Item = Noodle<A>> + use<A> {
	let mut enumerator = None;
	std::iter::from_fn(move || {
		let enumerator = enumerator.get_or_insert_with(|| {
			Enumerator::new(
				&aut,
				&[epsilon].into(),
				include_empty,
				order,
				Mode::Single,
				Vec::new(),
			)
		});
		enumerator.next_segments()
	})
}
/// Noodlify over multiple delimiters, omitting epsilon-only segments in a chain with at least two segments.
#[must_use]
pub fn noodlify_mult_eps<A: SegmentAutomaton>(
	aut: &A,
	epsilons: &BTreeSet<Symbol>,
	include_empty: bool,
) -> Vec<NoodleWithEpsilonsCounter<A>> {
	Enumerator::new(
		aut,
		epsilons,
		include_empty,
		NoodleOrder::Forward,
		Mode::Multiple,
		Vec::new(),
	)
	.collect()
}

/// Enumerate counter-annotated noodles on demand. The iterator owns the automaton and delimiter set.
pub fn noodlify_mult_eps_lazy<A: SegmentAutomaton>(
	aut: A,
	epsilons: BTreeSet<Symbol>,
	include_empty: bool,
	order: NoodleOrder,
) -> impl Iterator<Item = NoodleWithEpsilonsCounter<A>> + use<A> {
	let mut enumerator = None;
	std::iter::from_fn(move || {
		let enumerator = enumerator.get_or_insert_with(|| {
			Enumerator::new(
				&aut,
				&epsilons,
				include_empty,
				order,
				Mode::Multiple,
				Vec::new(),
			)
		});
		enumerator.next()
	})
}

fn empty_segment<A: SegmentAutomaton>() -> NoodleSegment<A> {
	NoodleSegment::with_levels(
		A::with_endpoints(1, [0].into_iter().collect(), SparseSet::new()),
		0,
		Vec::new(),
	)
}

fn renamed_levels(levels: &[Level], renaming: &[State], states: usize) -> Vec<Level> {
	if levels.is_empty() {
		return Vec::new();
	}
	let mut result = vec![0; states];
	for (&level, &state) in levels.iter().zip(renaming) {
		if state != State::MAX {
			result[state as usize] = level;
		}
	}
	result
}

/// The automaton primitives shared by the explicit and interval noodle engines.
#[doc(hidden)]
pub trait SegmentAutomaton: Clone + Default + Sized {
	fn initial(&self) -> &SparseSet;
	fn final_(&self) -> &SparseSet;
	fn num_states(&self) -> usize;
	fn num_posts(&self) -> usize;
	fn with_endpoints(num_posts: usize, initial: SparseSet, final_: SparseSet) -> Self;
	fn for_each_post(&self, state: State, visit: impl FnMut(Symbol, Symbol, &[State]));
	fn append_post(&mut self, state: State, lo: Symbol, hi: Symbol, targets: &[State]);
	fn append_shifted(&mut self, other: &Self, offset: State);
	fn grow_to(&mut self, num_states: usize);
	fn post_is_empty(&self, state: State) -> bool;
	fn add_edge(&mut self, source: State, lo: Symbol, hi: Symbol, target: State);
	fn remove_edge(&mut self, source: State, symbol: Symbol, target: State);
	fn trim(&mut self);
	fn trim_between(
		&self,
		initial: Option<&SparseSet>,
		final_: Option<&SparseSet>,
	) -> (Self, Vec<State>);
	fn unify_initial(&mut self);
	fn unify_final(&mut self);
	fn is_lang_empty(&self) -> bool;
	#[must_use]
	fn intersection(&self, rhs: &Self, first_epsilon: Symbol) -> Self;
	fn reduce_segment(
		&self,
		levels: &[Level],
		direction: ReductionDirection,
	) -> (Self, Vec<State>, Vec<Level>);
}

impl SegmentAutomaton for Nfa {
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
		for post in self.delta.state_post(state).iter() {
			visit(post.symbol, post.symbol, post.targets.as_slice());
		}
	}
	fn append_post(&mut self, state: State, lo: Symbol, _hi: Symbol, targets: &[State]) {
		if !targets.is_empty() {
			self.delta.mutable_state_post(state).push(SymbolPost {
				symbol: lo,
				targets: SmallStateSet::from_sorted(targets),
			});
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
	fn add_edge(&mut self, source: State, lo: Symbol, _hi: Symbol, target: State) {
		self.delta.add(source, lo, target);
	}
	fn remove_edge(&mut self, source: State, symbol: Symbol, target: State) {
		let post = self.delta.mutable_state_post(source);
		if let Ok(index) = post.search(symbol) {
			post[index].targets.remove(target);
			if post[index].targets.is_empty() {
				post.remove(index);
			}
		}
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
		product::product(
			self,
			rhs,
			product::ProductFinalStateCondition::And,
			first_epsilon,
		)
	}
	fn reduce_segment(
		&self,
		levels: &[Level],
		direction: ReductionDirection,
	) -> (Self, Vec<State>, Vec<Level>) {
		debug_assert_eq!(levels, []);
		let (aut, renaming) = reduce_simulation(self, direction);
		let map = (0..self.num_states() as State)
			.map(|state| renaming.get(state).unwrap_or(State::MAX))
			.collect();
		(aut, map, Vec::new())
	}
}

#[cfg(test)]
mod tests;
