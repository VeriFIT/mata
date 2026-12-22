use std::ptr;

use mata_core::ops::ta::{
	SimulationDirection, builder, collapse_by_height, collapse_by_predicates, compute_simulation,
	inclusion_counterexample, intersection, is_included, reduce_by_composed_simulation,
	reduce_by_simulation, transducer_builder,
};
use mata_core::ta::{
	Error, RankedAlphabet, Ta, TransducerTransition, Transition, Tree, TreeTransducer,
};
use mata_core::{Nfa, SmallStateSet, State};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppText, RawNfa, RawText, take_words};

unsafe extern "C" {
	fn mcb_ta_words(
		first: *const RawNfa,
		second: *const RawNfa,
		op: u32,
		length: *mut usize,
	) -> *mut u32;
	fn mcb_ta_text(first: *const RawNfa, op: u32, success: *mut i32) -> *mut RawText;
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Op {
	Evaluate,
	Accepts,
	Emptiness,
	Deterministic,
	Determinize,
	Trim,
	Inclusion,
	Witness,
	Downward,
	Upward,
	Reduce,
	ReduceComposed,
	Intersection,
	Predicates,
	PredicateLanguages,
	Height,
	Apply,
	Print,
	Build,
	RankError,
	Invert,
	TransducerPrint,
	TransducerBuild,
	TransducerRankError,
}

const SEED_STATES: State = 6;
const SHIFT: State = 5;

fn fixture(seed: &Nfa) -> Ta {
	let size = seed.num_states().min(SEED_STATES as usize) as State;
	let ranks = RankedAlphabet::from_pairs([(20, 3)]).unwrap();
	let mut aut = Ta::with_states((size + SHIFT) as usize, ranks).unwrap();
	aut.final_.insert(2);
	for rule in [
		Transition::nullary(0, 0),
		Transition::nullary(0, 1),
		Transition::nullary(1, 1),
		Transition::nullary(2, 0),
		Transition::nullary(0, 4),
		Transition::nullary(1, 4),
		Transition::new(3, vec![0, 1], 2),
		Transition::new(3, vec![1, 0], 3),
		Transition::new(3, vec![0, 4], 2),
		Transition::new(4, vec![2], 2),
	] {
		aut.add_transition(rule).unwrap();
	}
	for state in seed.initial.iter().filter(|&state| state < size) {
		aut.add_transition(Transition::nullary(6, state + SHIFT))
			.unwrap();
	}
	for state in seed.final_.iter().filter(|&state| state < size) {
		aut.final_.insert(state + SHIFT);
	}
	let edges = seed
		.delta
		.posts()
		.iter()
		.take(size as usize)
		.enumerate()
		.flat_map(|(source, post)| {
			post.iter().flat_map(move |post| {
				let size = size;
				post.targets
					.iter()
					.copied()
					.take_while(move |&target| target < size)
					.map(move |target| (source as State, post.symbol, target))
			})
		});
	for (source, symbol, target) in edges.take(24) {
		aut.add_transition(Transition::new(
			8 + symbol % 5,
			vec![source + SHIFT],
			target + SHIFT,
		))
		.unwrap();
	}
	if size != 0 {
		aut.add_transition(Transition::new(7, vec![SHIFT, SHIFT], 2))
			.unwrap();
	}
	aut
}

fn transducer(input: &Ta) -> TreeTransducer {
	let mut transducer = TreeTransducer::with_states(
		input.num_of_states(),
		input.delta.alphabet().clone(),
		RankedAlphabet::from_pairs([(52, 3)]).unwrap(),
	)
	.unwrap();
	transducer.final_ = input.final_.clone();
	for rule in input.delta.iter() {
		transducer
			.add_transition(TransducerTransition::new(
				rule.symbol,
				rule.children.clone(),
				rule.symbol + 32,
				rule.target,
			))
			.unwrap();
	}
	transducer
		.add_transition(TransducerTransition::nullary(1, 65, 1))
		.unwrap();
	transducer
}

fn trees() -> [Tree; 7] {
	let leaf = Tree::leaf;
	let ordered = || Tree::new(3, vec![leaf(2), leaf(1)]);
	let mut deep = ordered();
	for _ in 0..96 {
		deep = Tree::new(4, vec![deep]);
	}
	[
		leaf(0),
		ordered(),
		Tree::new(3, vec![leaf(1), leaf(2)]),
		Tree::new(3, vec![leaf(0), leaf(0)]),
		Tree::new(3, vec![leaf(1)]),
		leaf(999),
		deep,
	]
}

fn set_words(out: &mut Vec<u32>, states: &SmallStateSet) {
	out.push(states.len() as u32);
	out.extend_from_slice(states);
}

fn encode(aut: &Ta, numbering: &[State], out: &mut Vec<u32>) {
	let mut final_: Vec<_> = aut
		.final_
		.iter()
		.map(|&state| numbering[state as usize])
		.collect();
	final_.sort_unstable();
	out.extend([aut.num_of_states() as u32, final_.len() as u32]);
	out.extend(final_);
	out.push(aut.delta.alphabet().len() as u32);
	for (&symbol, &arity) in aut.delta.alphabet().arities() {
		out.extend([symbol, arity as u32]);
	}
	let mut rules: Vec<_> = aut
		.delta
		.iter()
		.map(|rule| {
			let children: Vec<_> = rule
				.children
				.iter()
				.map(|&child| numbering[child as usize])
				.collect();
			(rule.symbol, children, numbering[rule.target as usize])
		})
		.collect();
	rules.sort_unstable();
	out.push(rules.len() as u32);
	for (symbol, children, target) in rules {
		out.extend([symbol, children.len() as u32]);
		out.extend(children);
		out.push(target);
	}
}

fn encode_numbered(aut: &Ta, out: &mut Vec<u32>) {
	encode(
		aut,
		&(0..aut.num_of_states() as State).collect::<Vec<_>>(),
		out,
	);
}

fn encode_subsets(aut: &Ta, subsets: &[SmallStateSet], out: &mut Vec<u32>) {
	let mut order: Vec<_> = (0..subsets.len()).collect();
	order.sort_unstable_by_key(|&state| subsets[state].as_slice());
	let mut numbering = vec![0; subsets.len()];
	for (canonical, &original) in order.iter().enumerate() {
		numbering[original] = canonical as State;
		set_words(out, &subsets[original]);
	}
	encode(aut, &numbering, out);
}

// Product/quotient state IDs can depend on unordered C++ iteration. Compare the original size/ranks
// and the whole determinized structure, numbering reachable states by their first canonical rule.
fn encode_canonical(aut: &Ta, out: &mut Vec<u32>) {
	out.extend([
		aut.num_of_states() as u32,
		aut.final_.len() as u32,
		aut.delta.len() as u32,
	]);
	let det = aut.determinize().unwrap();
	let mut numbering = vec![State::MAX; det.num_of_states()];
	let mut next = 0;
	let mut enabled = Vec::new();
	while (next as usize) < numbering.len() {
		enabled.clear();
		for rule in det.delta.iter() {
			if numbering[rule.target as usize] == State::MAX
				&& rule
					.children
					.iter()
					.all(|&child| numbering[child as usize] != State::MAX)
			{
				enabled.push((
					rule.symbol,
					rule.children
						.iter()
						.map(|&child| numbering[child as usize])
						.collect::<Vec<_>>(),
					rule.target,
				));
			}
		}
		enabled.sort_unstable();
		assert!(
			!enabled.is_empty(),
			"subset construction produced an unreachable state"
		);
		for &(_, _, target) in &enabled {
			let id = &mut numbering[target as usize];
			if *id == State::MAX {
				*id = next;
				next += 1;
			}
		}
	}
	encode(&det, &numbering, out);
}

fn cpp_words(inputs: &[CppNfa], op: Op) -> CppOut {
	let mut length = 0;
	let second = inputs.get(1).map_or(ptr::null(), CppNfa::as_ptr);
	// SAFETY: operands are live and length points to writable storage; binary specs pass a second operand.
	let data = unsafe { mcb_ta_words(inputs[0].as_ptr(), second, op as u32, &raw mut length) };
	CppOut::Words(take_words(data, length))
}

fn cpp_text(inputs: &[CppNfa], op: Op) -> CppOut {
	let mut success = 0;
	// SAFETY: the operand is live and success points to writable storage.
	let data = unsafe { mcb_ta_text(inputs[0].as_ptr(), op as u32, &raw mut success) };
	let text = CppText::from_raw(data).expect("libmata returned no text");
	CppOut::Text(if success == 0 { Err(text) } else { Ok(text) })
}

fn rust_words(inputs: &[Nfa], op: Op) -> RustOut {
	let mut aut = fixture(&inputs[0]);
	let mut out = Vec::new();
	match op {
		Op::Evaluate => {
			for tree in trees() {
				set_words(&mut out, &aut.evaluate(&tree).unwrap());
			}
		}
		Op::Accepts => out.extend(
			trees()
				.iter()
				.map(|tree| u32::from(aut.accepts(tree).unwrap())),
		),
		Op::Emptiness => {
			out.push(u32::from(aut.is_lang_empty().unwrap()));
			out.push(
				aut.accepted_tree()
					.unwrap()
					.map_or(0, |tree| 1 + u32::from(aut.accepts(&tree).unwrap())),
			);
		}
		Op::Deterministic => out.push(u32::from(aut.is_deterministic())),
		Op::Determinize => {
			let (det, subsets) = aut.determinize_with_subset_map().unwrap();
			encode_subsets(&det, &subsets, &mut out);
		}
		Op::Trim => {
			out.extend(aut.trim_with_renaming().unwrap());
			encode_numbered(&aut, &mut out);
		}
		Op::Inclusion => out.push(u32::from(is_included(&aut, &fixture(&inputs[1])).unwrap())),
		Op::Witness => {
			let right = fixture(&inputs[1]);
			out.push(
				inclusion_counterexample(&aut, &right)
					.unwrap()
					.map_or(0, |tree| {
						1 + u32::from(aut.accepts(&tree).unwrap() && !right.accepts(&tree).unwrap())
					}),
			);
		}
		Op::Downward | Op::Upward => {
			let direction = if matches!(op, Op::Downward) {
				SimulationDirection::Downward
			} else {
				SimulationDirection::Upward
			};
			let relation = compute_simulation(&aut, direction).unwrap();
			out.push(relation.size() as u32);
			for q in 0..relation.size() {
				out.extend((0..relation.size()).map(|r| u32::from(relation.get(q, r))));
			}
		}
		Op::Reduce => encode_numbered(
			&reduce_by_simulation(&aut, SimulationDirection::Downward).unwrap(),
			&mut out,
		),
		Op::ReduceComposed => {
			encode_numbered(&reduce_by_composed_simulation(&aut).unwrap(), &mut out);
		}
		Op::Intersection => {
			encode_canonical(&intersection(&aut, &fixture(&inputs[1])).unwrap(), &mut out);
		}
		Op::Predicates | Op::PredicateLanguages => encode_canonical(
			&collapse_by_predicates(
				&aut,
				&[&fixture(&inputs[1])],
				matches!(op, Op::PredicateLanguages),
			)
			.unwrap(),
			&mut out,
		),
		Op::Height => encode_canonical(&collapse_by_height(&aut, 2).unwrap(), &mut out),
		Op::Apply => encode_canonical(
			&transducer(&aut).apply(&fixture(&inputs[1])).unwrap(),
			&mut out,
		),
		_ => unreachable!("text operation"),
	}
	RustOut::Words(out)
}

fn rust_text(inputs: &[Nfa], op: Op) -> RustOut {
	let mut aut = fixture(&inputs[0]);
	let result: Result<String, Error> = match op {
		Op::Print => aut.print_to_mata_with_alphabet(&builder::Alphabet::Int),
		Op::Build => builder::parse_from_mata(
			&aut.print_to_mata(),
			Some(&mut builder::Alphabet::Int),
			None,
		)
		.map(|result| result.print_to_mata()),
		Op::RankError => aut
			.add_transition(Transition::new(0, vec![0], 0))
			.map(|_| aut.print_to_mata()),
		Op::Invert => transducer(&aut)
			.invert()
			.map(|result| result.print_to_mata()),
		Op::TransducerPrint => {
			transducer(&aut).print_to_mata_with_alphabet(&builder::Alphabet::Int)
		}
		Op::TransducerBuild => transducer_builder::parse_from_mata(
			&transducer(&aut).print_to_mata(),
			Some(&mut builder::Alphabet::Int),
			None,
		)
		.map(|result| result.print_to_mata()),
		Op::TransducerRankError => {
			let mut transducer = transducer(&aut);
			transducer
				.add_transition(TransducerTransition::new(999, vec![0], 32, 0))
				.map(|_| transducer.print_to_mata())
		}
		_ => unreachable!("word operation"),
	};
	RustOut::Text(result.map_err(|error| error.to_string()))
}

macro_rules! spec {
	($name:literal, $arity:literal, $op:ident, $cpp:ident, $rust:ident) => {
		OpSpec {
			name: $name,
			arity: $arity,
			mutates: false,
			prepare: &[],
			cpp: |inputs| $cpp(inputs, Op::$op),
			rust: |inputs| $rust(inputs, Op::$op),
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		spec!("ta_evaluate", 1, Evaluate, cpp_words, rust_words),
		spec!("ta_accepts", 1, Accepts, cpp_words, rust_words),
		spec!("ta_is_lang_empty", 1, Emptiness, cpp_words, rust_words),
		spec!(
			"ta_is_deterministic",
			1,
			Deterministic,
			cpp_words,
			rust_words
		),
		spec!("ta_determinize", 1, Determinize, cpp_words, rust_words),
		spec!("ta_trim", 1, Trim, cpp_words, rust_words),
		spec!("ta_is_included", 2, Inclusion, cpp_words, rust_words),
		spec!("ta_inclusion_witness", 2, Witness, cpp_words, rust_words),
		spec!("ta_simulation_downward", 1, Downward, cpp_words, rust_words),
		spec!("ta_simulation_upward", 1, Upward, cpp_words, rust_words),
		spec!("ta_reduce_simulation", 1, Reduce, cpp_words, rust_words),
		spec!(
			"ta_reduce_composed_simulation",
			1,
			ReduceComposed,
			cpp_words,
			rust_words
		),
		spec!("ta_intersection", 2, Intersection, cpp_words, rust_words),
		spec!(
			"ta_collapse_by_predicates",
			2,
			Predicates,
			cpp_words,
			rust_words
		),
		spec!(
			"ta_collapse_by_predicate_languages",
			2,
			PredicateLanguages,
			cpp_words,
			rust_words
		),
		spec!("ta_collapse_by_height", 1, Height, cpp_words, rust_words),
		spec!("ta_transducer_apply", 2, Apply, cpp_words, rust_words),
		spec!("ta_print_to_mata", 1, Print, cpp_text, rust_text),
		spec!("ta_builder", 1, Build, cpp_text, rust_text),
		spec!("ta_rank_error", 1, RankError, cpp_text, rust_text),
		spec!("ta_transducer_invert", 1, Invert, cpp_text, rust_text),
		spec!(
			"ta_transducer_print_to_mata",
			1,
			TransducerPrint,
			cpp_text,
			rust_text
		),
		spec!(
			"ta_transducer_builder",
			1,
			TransducerBuild,
			cpp_text,
			rust_text
		),
		spec!(
			"ta_transducer_rank_error",
			1,
			TransducerRankError,
			cpp_text,
			rust_text
		),
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn ranked_tree_fixtures() {
		let empty = Nfa::default();
		let mut seed = Nfa::with_states(7);
		seed.initial.insert(0);
		seed.final_.insert(2);
		seed.add_transition(0, 0, 1);
		seed.add_transition(0, 0, 2);
		seed.add_transition(1, 0, 2);
		seed.add_transition(2, 1, 2);
		seed.add_transition(2, 5, 6);
		for spec in specs() {
			for (first, second) in [(&empty, &empty), (&seed, &empty), (&seed, &seed)] {
				let mut rust: Vec<_> = [first, second]
					.into_iter()
					.take(spec.arity)
					.cloned()
					.collect();
				let mut cpp: Vec<_> = rust
					.iter()
					.map(|aut| CppNfa::from_flat(&mata_core::flat::encode(aut)).unwrap())
					.collect();
				let c = (spec.cpp)(&mut cpp);
				let r = (spec.rust)(&mut rust);
				assert_eq!(
					crate::canon_cpp(c, &cpp, &rust),
					crate::canon_rust(r, &rust),
					"{}",
					spec.name
				);
			}
		}
	}
}
