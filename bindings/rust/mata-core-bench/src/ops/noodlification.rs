use std::cell::RefCell;
use std::rc::Rc;

use mata_core::nfaintv::NfaIntv;
use mata_core::nftintv::NftIntv;
use mata_core::ops::determinize::determinize_classical;
use mata_core::ops::minimize::minimize_hopcroft;
use mata_core::ops::noodlification::{
	self as noodles, NoodleOrder, SegmentAutomaton, SharedOperand,
};
use mata_core::ops::structural::concatenate_eps;
use mata_core::{DONT_CARE, EPSILON, JumpMode, Nfa, Nft, State};

use super::{CppOut, NftSpec, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppNft, RawNfa, RawNft, take_words};

unsafe extern "C" {
	fn mcb_noodlification(
		aut: *const RawNfa,
		kind: u32,
		order: u32,
		seed: u64,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_transducer_noodlification(
		aut: *const RawNft,
		kind: u32,
		order: u32,
		seed: u64,
		len: *mut usize,
	) -> *mut u32;
}

const MARK: u32 = EPSILON - 20;
const MARK2: u32 = EPSILON - 21;

fn order(kind: u32, seed: u64) -> NoodleOrder {
	match kind {
		0 | 1 => NoodleOrder::Forward,
		2 => NoodleOrder::Reverse,
		3 => NoodleOrder::SmallestFirst,
		4 => NoodleOrder::LargestFirst,
		5 => NoodleOrder::Random(seed),
		_ => unreachable!(),
	}
}

fn canonical_nfa(out: &mut Vec<u32>, aut: &Nfa) {
	let mut dfa = determinize_classical(aut);
	dfa.trim();
	if dfa.initial.is_empty() {
		out.push(0);
		return;
	}
	let dfa = minimize_hopcroft(&dfa).expect("determinized");
	out.push(dfa.num_states() as u32);
	let mut renaming = vec![State::MAX; dfa.num_states()];
	let mut states = vec![dfa.initial.as_slice()[0]];
	renaming[states[0] as usize] = 0;
	let mut cursor = 0;
	while let Some(&state) = states.get(cursor) {
		cursor += 1;
		let post = dfa.delta.state_post(state);
		out.extend([u32::from(dfa.final_.contains(state)), post.len() as u32]);
		for edge in post.iter() {
			let target = edge.targets.as_slice()[0];
			let renamed = &mut renaming[target as usize];
			if *renamed == State::MAX {
				*renamed = states.len() as State;
				states.push(target);
			}
			out.extend([edge.symbol, *renamed]);
		}
	}
}

fn canonical_nft(out: &mut Vec<u32>, nft: &Nft) {
	let aut = nft
		.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
		.expect("valid noodle levels")
		.aut;
	canonical_nfa(out, &aut);
}

fn noodles_words<A: SegmentAutomaton>(
	noodles: impl IntoIterator<Item = noodles::Noodle<A>>,
	write: impl Fn(&mut Vec<u32>, &A),
) -> Vec<u32> {
	let mut out = vec![0];
	for noodle in noodles {
		out[0] += 1;
		out.push(noodle.len() as u32);
		for segment in noodle {
			write(&mut out, &segment.to_nfa());
		}
	}
	out
}

fn counted_words<A: SegmentAutomaton>(
	noodles: impl IntoIterator<Item = noodles::NoodleWithEpsilonsCounter<A>>,
	write: impl Fn(&mut Vec<u32>, &A),
) -> Vec<u32> {
	let mut out = vec![0];
	for noodle in noodles {
		out[0] += 1;
		out.push(noodle.len() as u32);
		for (segment, counters) in noodle {
			out.push(counters.len() as u32);
			out.extend(counters);
			write(&mut out, &segment.to_nfa());
		}
	}
	out
}

fn canonical_intv(out: &mut Vec<u32>, aut: &NfaIntv) {
	// Benchmark operands are explicit and widening only restores their original symbols.
	canonical_nfa(out, &aut.to_nfa());
}

fn word_choices() -> Nfa {
	let mut aut = Nfa::with_states(4);
	aut.initial = [0, 1].into_iter().collect();
	aut.final_ = [2, 3].into_iter().collect();
	aut.delta.add(0, 1, 2);
	aut.delta.add(1, 2, 3);
	aut
}

fn marked(aut: &Nfa, second: u32) -> Nfa {
	let mut head = Nfa::with_states(7);
	head.initial.insert(0);
	head.final_ = [0, 1, 3, 6].into_iter().collect();
	for (s, a, t) in [
		(0, 1, 1),
		(0, 2, 2),
		(2, 3, 3),
		(0, 4, 4),
		(4, 5, 5),
		(5, 6, 6),
	] {
		head.delta.add(s, a, t);
	}
	let mut tail = Nfa::with_states(3);
	tail.initial = [0, 1].into_iter().collect();
	tail.final_.insert(2);
	tail.delta.add(0, 7, 2);
	let mut part = aut.clone();
	part.remove_epsilon(MARK);
	part.remove_epsilon(MARK2);
	concatenate_eps(
		&concatenate_eps(&head, &part, MARK, true),
		&tail,
		second,
		true,
	)
}

fn shared<A>(aut: A) -> SharedOperand<A> {
	Rc::new(RefCell::new(aut))
}

fn segmentation_words(aut: &Nfa) -> Vec<u32> {
	let aut = marked(aut, MARK2);
	let seg = noodles::Segmentation::new(&aut, &[MARK, MARK2].into());
	let depths = seg.get_epsilon_transitions_by_depth();
	let mut out = vec![depths.len() as u32];
	for edges in depths {
		out.push(edges.len() as u32);
		for edge in edges {
			out.extend([edge.source, edge.symbol, edge.target]);
		}
	}
	let visited = seg.get_visited_eps();
	out.push(visited.len() as u32);
	for (&state, counts) in visited {
		out.push(state);
		out.extend(noodles::process_eps_map(counts));
	}
	for segment in seg.get_untrimmed_segments() {
		canonical_nfa(&mut out, segment);
	}
	out
}

fn endpoint_counts<A: SegmentAutomaton>(out: &mut Vec<u32>, aut: &A) {
	out.extend([aut.initial().len() as u32, aut.final_().len() as u32]);
}

fn equation_mult_words<const ORDER: u32>(aut: &Nfa, order: NoodleOrder) -> Vec<u32> {
	let first = shared(word_choices());
	let lhs = [Rc::clone(&first), shared(Nfa::from_word(&[2]))];
	let rhs = [shared(aut.clone()), shared(Nfa::from_word(&[]))];
	let reduction = noodles::EquationReduction::None;
	let mut out = if ORDER == 0 {
		counted_words(
			noodles::noodlify_for_equation_mult_eps(&lhs, &rhs, false, reduction),
			canonical_nfa,
		)
	} else {
		counted_words(
			noodles::noodlify_for_equation_mult_eps_lazy(&lhs, &rhs, false, reduction, order),
			canonical_nfa,
		)
	};
	endpoint_counts(&mut out, &*first.borrow());
	endpoint_counts(&mut out, &*rhs[0].borrow());
	out
}

fn rust_words<const KIND: u32, const ORDER: u32, const SEED: u64>(aut: &Nfa) -> Vec<u32> {
	let order = order(ORDER, SEED);
	let reduction = noodles::EquationReduction::None;
	match KIND {
		0 => segmentation_words(aut),
		1 | 2 => {
			let aut = marked(aut, MARK);
			if ORDER == 0 {
				noodles_words(noodles::noodlify(&aut, MARK, KIND == 2), canonical_nfa)
			} else {
				noodles_words(
					noodles::noodlify_lazy(aut, MARK, KIND == 2, order),
					canonical_nfa,
				)
			}
		}
		3 => {
			let aut = marked(aut, MARK2);
			let eps = [MARK, MARK2].into();
			if ORDER == 0 {
				counted_words(noodles::noodlify_mult_eps(&aut, &eps, false), canonical_nfa)
			} else {
				counted_words(
					noodles::noodlify_mult_eps_lazy(aut, eps, false, order),
					canonical_nfa,
				)
			}
		}
		4 => {
			let mut first = word_choices();
			let mut second = Nfa::from_word(&[2]);
			let mut lhs = [&mut first, &mut second];
			let mut out = if ORDER == 0 {
				noodles_words(
					noodles::noodlify_for_equation(&mut lhs, aut, false, reduction),
					canonical_nfa,
				)
			} else {
				noodles_words(
					noodles::noodlify_for_equation_lazy(&mut lhs, aut, false, reduction, order),
					canonical_nfa,
				)
			};
			endpoint_counts(&mut out, &first);
			out
		}
		5 => {
			let mut first = word_choices();
			let mut second = Nfa::from_word(&[2]);
			let mut lhs = [&mut first, &mut second];
			let mut out = if ORDER == 0 {
				noodles_words(
					noodles::noodlify_for_equation_raw(&mut lhs, aut, false, reduction),
					canonical_nfa,
				)
			} else {
				noodles_words(
					noodles::noodlify_for_equation_raw_lazy(&mut lhs, aut, false, reduction, order),
					canonical_nfa,
				)
			};
			endpoint_counts(&mut out, &first);
			out
		}
		6 => equation_mult_words::<ORDER>(aut, order),
		7 => {
			let mut first = NfaIntv::from_nfa(&word_choices());
			let mut second = NfaIntv::from_nfa(&Nfa::from_word(&[2]));
			let mut out = noodles_words(
				noodles::noodlify_for_equation_intv(
					&mut [&mut first, &mut second],
					&NfaIntv::from_nfa(aut),
					false,
					reduction,
				),
				canonical_intv,
			);
			endpoint_counts(&mut out, &first);
			out
		}
		8 => {
			let first = shared(NfaIntv::from_nfa(&word_choices()));
			let lhs = [
				Rc::clone(&first),
				shared(NfaIntv::from_nfa(&Nfa::from_word(&[2]))),
			];
			let rhs = [
				shared(NfaIntv::from_nfa(aut)),
				shared(NfaIntv::from_nfa(&Nfa::from_word(&[]))),
			];
			let mut out = counted_words(
				noodles::noodlify_for_equation_intv_mult_eps(&lhs, &rhs, false, reduction),
				canonical_intv,
			);
			endpoint_counts(&mut out, &*first.borrow());
			endpoint_counts(&mut out, &*rhs[0].borrow());
			out
		}
		_ => unreachable!(),
	}
}

fn nfa_spec<const KIND: u32, const ORDER: u32, const SEED: u64>(name: &'static str) -> OpSpec {
	OpSpec {
		name,
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts: &mut [CppNfa]| {
			let mut len = 0;
			// SAFETY: the operand and output length are valid throughout the call.
			let data =
				unsafe { mcb_noodlification(auts[0].as_ptr(), KIND, ORDER, SEED, &raw mut len) };
			CppOut::Words(take_words(data, len))
		},
		rust: |auts| RustOut::Words(rust_words::<KIND, ORDER, SEED>(&auts[0])),
	}
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = vec![
		nfa_spec::<0, 0, 0>("noodle_segmentation"),
		nfa_spec::<1, 0, 0>("noodle_single"),
		nfa_spec::<2, 0, 0>("noodle_include_empty"),
		nfa_spec::<3, 0, 0>("noodle_multi"),
		nfa_spec::<4, 0, 0>("noodle_equation_ref"),
		nfa_spec::<5, 0, 0>("noodle_equation_ptr"),
		nfa_spec::<6, 0, 0>("noodle_equation_multi"),
		nfa_spec::<7, 0, 0>("noodle_equation_interval"),
		nfa_spec::<8, 0, 0>("noodle_equation_interval_multi"),
	];
	specs.extend(lazy_specs());
	specs
}

// Lazy enumeration needs libmata's `std::generator` support, which Emscripten lacks (the C++ glue
// throws, so the fixtures cannot run there).
#[cfg(mata_generator_support)]
fn lazy_specs() -> Vec<OpSpec> {
	vec![
		nfa_spec::<1, 1, 0>("noodle_single_lazy_forward"),
		nfa_spec::<1, 2, 0>("noodle_single_lazy_reverse"),
		nfa_spec::<1, 3, 0>("noodle_single_lazy_smallest"),
		nfa_spec::<1, 4, 0>("noodle_single_lazy_largest"),
		nfa_spec::<1, 5, 24>("noodle_single_lazy_random"),
		nfa_spec::<3, 1, 0>("noodle_multi_lazy_forward"),
		nfa_spec::<3, 2, 0>("noodle_multi_lazy_reverse"),
		nfa_spec::<3, 3, 0>("noodle_multi_lazy_smallest"),
		nfa_spec::<3, 4, 0>("noodle_multi_lazy_largest"),
		nfa_spec::<3, 5, 24>("noodle_multi_lazy_random"),
		nfa_spec::<3, 5, 2026>("noodle_multi_lazy_random_second_seed"),
		nfa_spec::<4, 1, 0>("noodle_equation_ref_lazy_forward"),
		nfa_spec::<4, 5, 24>("noodle_equation_ref_lazy"),
		nfa_spec::<5, 2, 0>("noodle_equation_ptr_lazy"),
		nfa_spec::<6, 1, 0>("noodle_equation_multi_lazy_forward"),
		nfa_spec::<6, 5, 24>("noodle_equation_multi_lazy"),
	]
}

#[cfg(not(mata_generator_support))]
fn lazy_specs() -> Vec<OpSpec> {
	Vec::new()
}

fn rust_nft<const KIND: u32, const ORDER: u32, const SEED: u64>(nft: &Nft) -> Vec<u32> {
	let input = [Nfa::from_word(&[1]), Nfa::from_word(&[2])];
	let output = [Nfa::from_word(&[1, 2]), Nfa::from_word(&[])];
	let mut out = vec![0];
	if KIND >= 2 {
		let input = input.map(|aut| shared(NfaIntv::from_nfa(&aut)));
		let output = output.map(|aut| shared(NfaIntv::from_nfa(&aut)));
		let result = noodles::noodlify_for_transducer_intv(
			&NftIntv::from_nft(nft),
			&input,
			&output,
			KIND != 3,
			KIND != 4,
		)
		.expect("valid transducer fixture");
		for noodle in result {
			out[0] += 1;
			out.push(noodle.len() as u32);
			for element in noodle {
				out.extend([element.input_index, element.output_index]);
				canonical_nft(&mut out, &element.transducer.to_nft());
				canonical_intv(&mut out, &element.input_aut);
				canonical_intv(&mut out, &element.output_aut);
			}
		}
	} else {
		let input = input.map(shared);
		let output = output.map(shared);
		let result = if ORDER == 0 {
			noodles::noodlify_for_transducer(nft, &input, &output, true, KIND == 0)
		} else {
			noodles::noodlify_for_transducer_lazy(
				nft,
				&input,
				&output,
				true,
				KIND == 0,
				order(ORDER, SEED),
			)
			.expect("valid transducer fixture")
			.collect::<Result<Vec<_>, _>>()
		}
		.expect("valid transducer fixture");
		for noodle in result {
			out[0] += 1;
			out.push(noodle.len() as u32);
			for element in noodle {
				out.extend([element.input_index, element.output_index]);
				canonical_nft(&mut out, &element.transducer);
				canonical_nfa(&mut out, &element.input_aut);
				canonical_nfa(&mut out, &element.output_aut);
			}
		}
	}
	out
}

fn nft_spec<const KIND: u32, const ORDER: u32, const SEED: u64>(name: &'static str) -> NftSpec {
	NftSpec {
		name,
		arity: 1,
		mutates: false,
		prepare: &["skip_single_level", "skip_unwindable"],
		cpp: |auts: &mut [CppNft]| {
			let mut len = 0;
			// SAFETY: the operand and output length are valid throughout the call.
			let data = unsafe {
				mcb_transducer_noodlification(auts[0].as_ptr(), KIND, ORDER, SEED, &raw mut len)
			};
			CppOut::Words(take_words(data, len))
		},
		rust: |auts| RustOut::Words(rust_nft::<KIND, ORDER, SEED>(&auts[0])),
	}
}

pub(super) fn nft_specs() -> Vec<NftSpec> {
	let mut specs = vec![
		nft_spec::<0, 0, 0>("noodle_transducer"),
		nft_spec::<1, 0, 0>("noodle_transducer_general"),
		nft_spec::<2, 0, 0>("noodle_transducer_interval"),
		nft_spec::<3, 0, 0>("noodle_transducer_interval_unreduced"),
		nft_spec::<4, 0, 0>("noodle_transducer_interval_general"),
	];
	specs.extend(nft_lazy_specs());
	specs
}

#[cfg(mata_generator_support)]
fn nft_lazy_specs() -> Vec<NftSpec> {
	vec![
		nft_spec::<0, 1, 0>("noodle_transducer_lazy_forward"),
		nft_spec::<0, 5, 24>("noodle_transducer_lazy_random"),
	]
}

#[cfg(not(mata_generator_support))]
fn nft_lazy_specs() -> Vec<NftSpec> {
	Vec::new()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn noodle_nfa_differential_fixtures() {
		for aut in [Nfa::from_word(&[1, 2]), Nfa::from_word(&[]), Nfa::new()] {
			for spec in specs() {
				let mut rust = vec![aut.clone()];
				let mut cpp =
					vec![CppNfa::from_flat(&mata_core::flat::encode(&aut)).expect("flat fixture")];
				let CppOut::Words(expected) = (spec.cpp)(&mut cpp) else {
					unreachable!()
				};
				let RustOut::Words(actual) = (spec.rust)(&mut rust) else {
					unreachable!()
				};
				assert_eq!(actual, expected, "{}", spec.name);
			}
		}
	}

	#[test]
	fn noodle_nft_differential_fixtures() {
		let mut identity = Nft::with_states(3, 2);
		identity.aut.initial.insert(0);
		identity.aut.final_.insert(0);
		for symbol in [1, 2] {
			identity.levels.set(symbol, 1);
			identity.aut.delta.add(0, symbol, symbol);
			identity.aut.delta.add(symbol, symbol, 0);
		}
		for spec in nft_specs() {
			super::super::check_nft_fixture(spec, &identity);
		}
		let mut jumps = Nft::with_states(1, 2);
		jumps.aut.initial.insert(0);
		jumps.aut.final_.insert(0);
		for symbol in [1, 2] {
			jumps.aut.delta.add(0, symbol, 0);
		}
		for spec in nft_specs()
			.into_iter()
			.filter(|spec| spec.name.contains("interval"))
		{
			super::super::check_nft_fixture(spec, &jumps);
		}
	}
}
