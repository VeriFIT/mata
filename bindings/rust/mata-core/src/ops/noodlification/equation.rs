use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use crate::ops::reduce::{ParameterMap, ReductionDirection};
use crate::{EPSILON, Nfa, State, Symbol};

use super::{
	Noodle, NoodleOrder, NoodleWithEpsilonsCounter, SegmentAutomaton, noodlify_lazy,
	noodlify_mult_eps_lazy,
};

/// The reduction passes on an equation's product.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EquationReduction {
	/// Do not reduce the product.
	#[default]
	None,
	/// Apply forward simulation reduction.
	Forward,
	/// Apply backward simulation reduction.
	Backward,
	/// Apply forward simulation reduction followed by backward simulation reduction.
	Bidirectional,
}

impl From<&ParameterMap> for EquationReduction {
	fn from(params: &ParameterMap) -> Self {
		match params.get("reduce").map(String::as_str) {
			Some("forward") => Self::Forward,
			Some("backward") => Self::Backward,
			Some("bidirectional") => Self::Bidirectional,
			_ => Self::None,
		}
	}
}

/// An automaton that can occur more than once in an equation or on the input and output tracks.
pub type SharedOperand<A = Nfa> = Rc<RefCell<A>>;

pub(super) fn unify_shared<A: SegmentAutomaton>(
	lhs: &[SharedOperand<A>],
	rhs: &[SharedOperand<A>],
) {
	let mut unified = HashSet::new();
	for aut in lhs.iter().chain(rhs) {
		if unified.insert(Rc::as_ptr(aut)) {
			let mut aut = aut.borrow_mut();
			aut.unify_initial();
			aut.unify_final();
		}
	}
}

pub(super) fn concatenate_shared<A: SegmentAutomaton>(
	parts: &[SharedOperand<A>],
	delimiter: Symbol,
) -> A {
	let borrowed = parts.iter().map(|aut| aut.borrow()).collect::<Vec<_>>();
	let parts = borrowed.iter().map(|aut| &**aut).collect::<Vec<_>>();
	concatenate_delimited(&parts, delimiter)
}

pub(super) fn concatenate_delimited<A: SegmentAutomaton>(parts: &[&A], delimiter: Symbol) -> A {
	let Some((&first, remaining)) = parts.split_first() else {
		return A::default();
	};
	let Some(&last) = remaining.last() else {
		return first.clone();
	};
	let mut states = first.num_states();
	let mut prev = first;
	for &part in remaining {
		states = states
			.checked_add(part.num_states())
			.filter(|&n| n <= State::MAX as usize)
			.expect("concatenation exhausts the state space");
		if prev.initial().is_empty()
			|| prev.final_().is_empty()
			|| part.initial().is_empty()
			|| part.final_().is_empty()
		{
			return A::default();
		}
		prev = part;
	}
	let final_offset = (states - last.num_states()) as State;
	let finals = last
		.final_()
		.iter()
		.map(|state| final_offset + state)
		.collect();
	let mut result = A::with_endpoints(states, first.initial().clone(), finals);
	let mut offset = 0;
	let mut shifted = Vec::new();
	for (i, &part) in parts.iter().enumerate() {
		for source in 0..part.num_posts() as State {
			part.for_each_post(source, |lo, hi, targets| {
				if offset == 0 {
					result.append_post(source, lo, hi, targets);
				} else {
					shifted.clear();
					shifted.extend(targets.iter().map(|target| offset + target));
					result.append_post(offset + source, lo, hi, &shifted);
				}
			});
		}
		let next_offset = offset + part.num_states() as State;
		if let Some(next) = parts.get(i + 1) {
			for fin in part.final_() {
				for init in next.initial() {
					result.add_edge(offset + fin, delimiter, delimiter, next_offset + init);
				}
			}
		}
		offset = next_offset;
	}
	result
}

fn finish_product<A: SegmentAutomaton>(mut product: A, reduction: EquationReduction) -> Option<A> {
	product.trim();
	if product.initial().is_empty() {
		return None;
	}
	if matches!(
		reduction,
		EquationReduction::Forward | EquationReduction::Bidirectional
	) {
		product = product.reduce_segment(&[], ReductionDirection::Forward).0;
	}
	if matches!(
		reduction,
		EquationReduction::Backward | EquationReduction::Bidirectional
	) {
		product = product.reduce_segment(&[], ReductionDirection::Backward).0;
	}
	Some(product)
}

pub(super) fn left_side_product<A: SegmentAutomaton>(
	lhs: &mut [&mut A],
	rhs: &A,
	unify: bool,
	reduction: EquationReduction,
) -> Option<A> {
	if unify {
		for aut in lhs.iter_mut() {
			(**aut).unify_initial();
			(**aut).unify_final();
		}
	}
	if lhs.is_empty() || rhs.is_lang_empty() {
		return None;
	}
	let parts = lhs.iter().map(|aut| &**aut).collect::<Vec<_>>();
	let left = concatenate_delimited(&parts, EPSILON);
	finish_product(left.intersection(rhs, EPSILON), reduction)
}

pub(super) fn both_sides_product<A: SegmentAutomaton>(
	lhs: &[SharedOperand<A>],
	rhs: &[SharedOperand<A>],
	reduction: EquationReduction,
) -> Option<A> {
	if lhs.is_empty() || rhs.is_empty() {
		return None;
	}
	unify_shared(lhs, rhs);
	let left = concatenate_shared(lhs, EPSILON);
	let right = concatenate_shared(rhs, EPSILON - 1);
	finish_product(left.intersection(&right, EPSILON - 1), reduction)
}

/// Noodlify an equation with one right-hand automaton, unifying the endpoints of every left operand in place.
pub fn noodlify_for_equation(
	lhs: &mut [&mut Nfa],
	rhs: &Nfa,
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<Noodle> {
	noodlify_for_equation_lazy(lhs, rhs, include_empty, reduction, NoodleOrder::Forward).collect()
}

/// Lazy version of [`noodlify_for_equation`]. The product and the left-side mutation happen before enumeration.
pub fn noodlify_for_equation_lazy(
	lhs: &mut [&mut Nfa],
	rhs: &Nfa,
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = Noodle> + use<> {
	left_side_product(lhs, rhs, true, reduction)
		.into_iter()
		.flat_map(move |aut| noodlify_lazy(aut, EPSILON, include_empty, order))
}

/// Raw-reference pointer overload: only unify the left operands' endpoints when reduction is enabled.
pub fn noodlify_for_equation_raw(
	lhs: &mut [&mut Nfa],
	rhs: &Nfa,
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<Noodle> {
	noodlify_for_equation_raw_lazy(lhs, rhs, include_empty, reduction, NoodleOrder::Forward)
		.collect()
}

/// Lazy version of [`noodlify_for_equation_raw`].
pub fn noodlify_for_equation_raw_lazy(
	lhs: &mut [&mut Nfa],
	rhs: &Nfa,
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = Noodle> + use<> {
	left_side_product(lhs, rhs, reduction != EquationReduction::None, reduction)
		.into_iter()
		.flat_map(move |aut| noodlify_lazy(aut, EPSILON, include_empty, order))
}

/// Shared-pointer overload: only unify the left operands' endpoints when reduction is enabled.
pub fn noodlify_for_equation_ptr(
	lhs: &[SharedOperand],
	rhs: &SharedOperand,
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<Noodle> {
	noodlify_for_equation_ptr_lazy(lhs, rhs, include_empty, reduction, NoodleOrder::Forward)
		.collect()
}

/// Lazy version of [`noodlify_for_equation_ptr`].
pub fn noodlify_for_equation_ptr_lazy(
	lhs: &[SharedOperand],
	rhs: &SharedOperand,
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = Noodle> + use<> {
	if reduction != EquationReduction::None {
		unify_shared(lhs, &[]);
	}
	let rhs = rhs.borrow();
	let product = if lhs.is_empty() || rhs.is_lang_empty() {
		None
	} else {
		finish_product(
			concatenate_shared(lhs, EPSILON).intersection(&rhs, EPSILON),
			reduction,
		)
	};
	product
		.into_iter()
		.flat_map(move |aut| noodlify_lazy(aut, EPSILON, include_empty, order))
}

/// Noodlify an equation with operands on both sides. Unify each distinct operand once, in place.
pub fn noodlify_for_equation_mult_eps(
	lhs: &[SharedOperand],
	rhs: &[SharedOperand],
	include_empty: bool,
	reduction: EquationReduction,
) -> Vec<NoodleWithEpsilonsCounter> {
	noodlify_for_equation_mult_eps_lazy(lhs, rhs, include_empty, reduction, NoodleOrder::Forward)
		.collect()
}

/// Lazy version of [`noodlify_for_equation_mult_eps`]; counters are ordered as `(left, right)`.
pub fn noodlify_for_equation_mult_eps_lazy(
	lhs: &[SharedOperand],
	rhs: &[SharedOperand],
	include_empty: bool,
	reduction: EquationReduction,
	order: NoodleOrder,
) -> impl Iterator<Item = NoodleWithEpsilonsCounter> + use<> {
	both_sides_product(lhs, rhs, reduction)
		.into_iter()
		.flat_map(move |aut| {
			noodlify_mult_eps_lazy(aut, [EPSILON, EPSILON - 1].into(), include_empty, order)
		})
}
