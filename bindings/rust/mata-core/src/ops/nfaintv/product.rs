//! Native interval products and intersection witnesses.

use std::fmt;

use crate::nfaintv::{Interval, IntervalPost, IntervalPostEntry, NfaIntv};
use crate::ops::product::ProductFinalStateCondition;
use crate::{EPSILON, Run, SmallStateSet, State, Symbol};

#[derive(Clone, Copy)]
struct Visit {
	lhs: State,
	rhs: State,
	parent: usize,
	symbol: Symbol,
}

struct Pairs {
	by_product: Vec<(State, State)>,
	by_pair: Vec<State>,
	rhs_states: usize,
}

impl Pairs {
	fn new(lhs_states: usize, rhs_states: usize) -> Self {
		Self {
			by_product: Vec::new(),
			by_pair: vec![State::MAX; lhs_states.saturating_mul(rhs_states)],
			rhs_states,
		}
	}

	fn get_or_create(
		&mut self,
		lhs: State,
		rhs: State,
		worklist: &mut Vec<State>,
	) -> (State, bool) {
		let slot = &mut self.by_pair[lhs as usize * self.rhs_states + rhs as usize];
		if *slot != State::MAX {
			return (*slot, false);
		}
		let state = self.by_product.len() as State;
		assert!(
			self.by_product.len() < State::MAX as usize,
			"state space exhausted"
		);
		*slot = state;
		self.by_product.push((lhs, rhs));
		worklist.push(state);
		(state, true)
	}
}

/// The mapping of reachable operand pairs to product states.
pub struct ProductStateMap {
	pairs: Pairs,
}

impl fmt::Debug for ProductStateMap {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("ProductStateMap")
			.field("operand_pairs", &self.pairs.by_product)
			.finish_non_exhaustive()
	}
}

impl ProductStateMap {
	/// The product state of an operand pair, if that pair was reached.
	#[must_use]
	pub fn product_state(&self, lhs: State, rhs: State) -> Option<State> {
		let state = self
			.pairs
			.by_pair
			.get(lhs as usize * self.pairs.rhs_states + rhs as usize)
			.copied()
			.unwrap_or(State::MAX);
		(state != State::MAX).then_some(state)
	}

	/// Operand pairs indexed by their product state.
	#[must_use]
	pub fn operand_pairs(&self) -> &[(State, State)] {
		&self.pairs.by_product
	}
}

/// The synchronized and one-sided entries of a post, split at `first_epsilon`.
fn sides(post: &IntervalPost, first_epsilon: u64) -> (&[IntervalPostEntry], &[IntervalPostEntry]) {
	let entries = post.entries();
	let split = entries.partition_point(|e| u64::from(e.interval.lo) < first_epsilon);
	let epsilon = entries.partition_point(|e| u64::from(e.interval.hi) < first_epsilon);
	(&entries[..split], &entries[epsilon..])
}

fn epsilon_part(entry: &IntervalPostEntry, first_epsilon: u64) -> Interval {
	Interval::new(
		(u64::from(entry.interval.lo).max(first_epsilon)) as Symbol,
		entry.interval.hi,
	)
}

fn for_each_overlap(
	lhs: &[IntervalPostEntry],
	rhs: &[IntervalPostEntry],
	first_epsilon: u64,
	mut visit: impl FnMut(Interval, &IntervalPostEntry, &IntervalPostEntry) -> bool,
) -> bool {
	let (mut i, mut j) = (0, 0);
	while let (Some(a), Some(b)) = (lhs.get(i), rhs.get(j)) {
		let a_hi = u64::from(a.interval.hi).min(first_epsilon - 1);
		let b_hi = u64::from(b.interval.hi).min(first_epsilon - 1);
		let lo = a.interval.lo.max(b.interval.lo);
		let hi = a_hi.min(b_hi);
		if u64::from(lo) <= hi && !visit(Interval::new(lo, hi as Symbol), a, b) {
			return false;
		}
		if a_hi < b_hi {
			i += 1;
		} else {
			j += 1;
		}
	}
	true
}

/// Product with a caller-supplied final-state condition.
#[must_use]
pub fn product_by(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> NfaIntv {
	product_impl(lhs, rhs, final_condition, first_epsilon).0
}

/// Custom product together with its operand-pair state map.
#[must_use]
pub fn product_by_with_state_map(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> (NfaIntv, ProductStateMap) {
	let (result, pairs) = product_impl(lhs, rhs, final_condition, first_epsilon);
	(result, ProductStateMap { pairs })
}

fn product_impl(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> (NfaIntv, Pairs) {
	let mut product = NfaIntv::new();
	let mut pairs = Pairs::new(lhs.num_states(), rhs.num_states());
	let mut worklist = Vec::new();
	let first_epsilon = first_epsilon.map_or(u64::from(EPSILON) + 1, u64::from);
	macro_rules! create {
		($lhs_state:expr, $rhs_state:expr) => {{
			let (state, fresh) = pairs.get_or_create($lhs_state, $rhs_state, &mut worklist);
			if fresh && final_condition($lhs_state, $rhs_state) {
				product.final_.insert(state);
			}
			state
		}};
	}
	for lhs_initial in &lhs.initial {
		for rhs_initial in &rhs.initial {
			product.initial.insert(create!(lhs_initial, rhs_initial));
		}
	}
	while let Some(source) = worklist.pop() {
		let (lhs_source, rhs_source) = pairs.by_product[source as usize];
		let (lhs_ordinary, lhs_epsilons) = sides(&lhs.delta[lhs_source], first_epsilon);
		let (rhs_ordinary, rhs_epsilons) = sides(&rhs.delta[rhs_source], first_epsilon);
		let mut post = IntervalPost::new();
		for_each_overlap(
			lhs_ordinary,
			rhs_ordinary,
			first_epsilon,
			|overlap, a, b| {
				let mut targets = SmallStateSet::new();
				targets.reserve(a.targets.len() * b.targets.len());
				for &lhs_target in &a.targets {
					for &rhs_target in &b.targets {
						targets.push_back(create!(lhs_target, rhs_target));
					}
				}
				targets.as_mut_slice().sort_unstable();
				post.append(overlap, targets);
				true
			},
		);
		for entry in lhs_epsilons {
			for &target in &entry.targets {
				post.add(
					epsilon_part(entry, first_epsilon),
					create!(target, rhs_source),
				);
			}
		}
		for entry in rhs_epsilons {
			for &target in &entry.targets {
				post.add(
					epsilon_part(entry, first_epsilon),
					create!(lhs_source, target),
				);
			}
		}
		if !post.is_empty() {
			*product.delta.mutable_post(source) = post;
		}
	}
	product.delta.grow_to(pairs.by_product.len());
	(product, pairs)
}

/// The product selected by `final_condition`; symbols from `first_epsilon` move one side only.
#[must_use]
pub fn product(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	final_condition: ProductFinalStateCondition,
	first_epsilon: Symbol,
) -> NfaIntv {
	match final_condition {
		ProductFinalStateCondition::Or => {
			if lhs.initial.is_empty() || lhs.final_.is_empty() {
				return rhs.clone();
			}
			if rhs.initial.is_empty() || rhs.final_.is_empty() {
				return lhs.clone();
			}
			product_by(
				lhs,
				rhs,
				|l, r| lhs.final_.contains(l) || rhs.final_.contains(r),
				Some(first_epsilon),
			)
		}
		ProductFinalStateCondition::And => {
			if [lhs, rhs]
				.iter()
				.any(|aut| aut.initial.is_empty() || aut.final_.is_empty())
			{
				return NfaIntv::new();
			}
			product_by(
				lhs,
				rhs,
				|l, r| lhs.final_.contains(l) && rhs.final_.contains(r),
				Some(first_epsilon),
			)
		}
	}
}

/// Intersection preserving one-sided moves at and above `first_epsilon`.
#[must_use]
pub fn intersection(lhs: &NfaIntv, rhs: &NfaIntv, first_epsilon: Symbol) -> NfaIntv {
	product(lhs, rhs, ProductFinalStateCondition::And, first_epsilon)
}

/// Union of two complete deterministic automata by an OR-final product.
///
/// # Panics
/// When either operand is nondeterministic or incomplete over its used intervals.
#[must_use]
pub fn union_det_complete(lhs: &NfaIntv, rhs: &NfaIntv) -> NfaIntv {
	assert!(
		lhs.is_deterministic() && rhs.is_deterministic(),
		"union_det_complete requires deterministic automata"
	);
	assert!(
		lhs.is_complete(&[]).unwrap() && rhs.is_complete(&[]).unwrap(),
		"union_det_complete requires complete automata"
	);
	product(lhs, rhs, ProductFinalStateCondition::Or, EPSILON)
}

/// `None` when the intersection is nonempty; then the optional run witnesses a shortest DFS path.
#[must_use]
pub fn intersection_witness(lhs: &NfaIntv, rhs: &NfaIntv, first_epsilon: Symbol) -> Option<Run> {
	let first_epsilon = u64::from(first_epsilon);
	let mut pairs = Pairs::new(lhs.num_states(), rhs.num_states());
	let mut visits = Vec::<Visit>::new();
	let mut worklist = Vec::<usize>::new();
	let mut accepting = None;
	macro_rules! visit {
		($lhs_state:expr, $rhs_state:expr, $parent:expr, $symbol:expr) => {{
			let lhs_state = $lhs_state;
			let rhs_state = $rhs_state;
			let mut unused = Vec::new();
			let (state, fresh) = pairs.get_or_create(lhs_state, rhs_state, &mut unused);
			debug_assert!(unused.is_empty());
			if !fresh {
				true
			} else {
				let index = state as usize;
				visits.push(Visit {
					lhs: lhs_state,
					rhs: rhs_state,
					parent: $parent.unwrap_or(index),
					symbol: $symbol,
				});
				if lhs.final_.contains(lhs_state) && rhs.final_.contains(rhs_state) {
					accepting = Some(index);
					false
				} else {
					worklist.push(index);
					true
				}
			}
		}};
	}
	'initials: for l in &lhs.initial {
		for r in &rhs.initial {
			if !visit!(l, r, None, 0) {
				break 'initials;
			}
		}
	}
	while accepting.is_none()
		&& let Some(source) = worklist.pop()
	{
		let Visit { lhs: l, rhs: r, .. } = visits[source];
		let (lo, le) = sides(&lhs.delta[l], first_epsilon);
		let (ro, re) = sides(&rhs.delta[r], first_epsilon);
		if !for_each_overlap(lo, ro, first_epsilon, |overlap, a, b| {
			for &lt in &a.targets {
				for &rt in &b.targets {
					if !visit!(lt, rt, Some(source), overlap.lo) {
						return false;
					}
				}
			}
			true
		}) {
			break;
		}
		let mut one_sided = |entries: &[IntervalPostEntry], left: bool| {
			for entry in entries {
				for &target in &entry.targets {
					let (l, r) = if left { (target, r) } else { (l, target) };
					if !visit!(l, r, Some(source), epsilon_part(entry, first_epsilon).lo) {
						return false;
					}
				}
			}
			true
		};
		if !one_sided(le, true) {
			break;
		}
		one_sided(re, false);
	}
	accepting.map(|index| {
		let mut word = Vec::new();
		let mut at = index;
		while visits[at].parent != at {
			if u64::from(visits[at].symbol) < first_epsilon {
				word.push(visits[at].symbol);
			}
			at = visits[at].parent;
		}
		word.reverse();
		Run {
			word,
			path: Vec::new(),
		}
	})
}

/// Whether the intersection language is empty.
#[must_use]
pub fn is_intersection_empty(lhs: &NfaIntv, rhs: &NfaIntv, first_epsilon: Symbol) -> bool {
	intersection_witness(lhs, rhs, first_epsilon).is_none()
}
