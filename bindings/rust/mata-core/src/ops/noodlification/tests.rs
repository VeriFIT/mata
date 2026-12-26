use std::cell::RefCell;
use std::rc::Rc;

use crate::nfaintv::{Interval, NfaIntv};
use crate::nftintv::NftIntv;
use crate::{EPSILON, JumpMode};

use super::*;

fn fixture(
	states: usize,
	initial: &[State],
	final_: &[State],
	transitions: &[(State, Symbol, State)],
) -> Nfa {
	let mut aut = Nfa::with_states(states);
	aut.initial = initial.iter().copied().collect();
	aut.final_ = final_.iter().copied().collect();
	for &(source, symbol, target) in transitions {
		aut.delta.add(source, symbol, target);
	}
	aut
}

/// Parts of different sizes, with a state beyond the end of the middle part's posts: each part must keep its
/// own state range, joined only by the delimiter.
#[test]
fn delimited_concatenation_keeps_each_part_in_its_state_range() {
	let first = fixture(2, &[0], &[1], &[(0, 1, 1)]);
	let middle = fixture(4, &[0], &[2], &[(0, 2, 1), (1, 2, 2)]);
	let last = fixture(2, &[0], &[1], &[(0, 3, 1)]);
	let result = equation::concatenate_delimited(&[&first, &middle, &last], 9);
	assert_eq!(result.num_states(), 8);
	assert!(result.is_in_lang(&[1, 9, 2, 2, 9, 3], false));
	assert!(!result.is_in_lang(&[1, 9, 2, 9, 3], false));
	assert!(!result.is_in_lang(&[1, 9, 2, 2], false));
}

#[test]
fn segmentation_preserves_last_visit_counters_and_first_visit_worklist() {
	let eps = [EPSILON, EPSILON - 1].into();
	let aut = fixture(
		4,
		&[0],
		&[2],
		&[
			(0, EPSILON, 1),
			(0, EPSILON - 1, 1),
			(1, 7, 2),
			(3, EPSILON, 3),
		],
	);
	let seg = Segmentation::new(&aut, &eps);
	assert_eq!(
		seg.get_epsilon_transitions(0)
			.iter()
			.map(|edge| edge.symbol)
			.collect::<Vec<_>>(),
		[EPSILON - 1, EPSILON]
	);
	assert_eq!(seg.get_epsilon_transitions(3), []);
	assert_eq!(
		seg.get_epsilon_depths()[&0],
		seg.get_epsilon_depth_trans_map()[&0][&0]
	);
	assert_eq!(process_eps_map(&seg.get_visited_eps()[&1]), [1, 0]);
	assert_eq!(process_eps_map(&seg.get_visited_eps()[&2]), [0, 1]);
	assert_eq!(seg.get_untrimmed_segments()[1].initial.as_slice(), [1]);
	assert!(seg.get_segments()[0].is_in_lang(&[], false));
	assert!(seg.get_segments()[1].is_in_lang(&[7], false));
	let result = noodlify_mult_eps(&aut, &eps, false);
	assert_eq!(result.len(), 1);
	assert_eq!(result[0].len(), 1);
	assert_eq!(result[0][0].1, [1, 0]);
	assert!(result[0][0].0.to_nfa().is_in_lang(&[7], false));
}

#[test]
fn shared_segment_automaton_keeps_each_initial_language() {
	let aut = fixture(
		5,
		&[0],
		&[4],
		&[
			(0, 1, 1),
			(1, EPSILON, 2),
			(1, EPSILON, 3),
			(2, 2, 4),
			(3, 3, 4),
		],
	);
	let noodles = noodlify(&aut, EPSILON, false);
	assert_eq!(noodles.len(), 2);
	let (left, right) = (&noodles[0][1], &noodles[1][1]);
	assert!(Arc::ptr_eq(&left.automaton, &right.automaton));
	assert!(left.to_nfa().is_in_lang(&[2], false));
	assert!(!left.to_nfa().is_in_lang(&[3], false));
	assert!(right.to_nfa().is_in_lang(&[3], false));
	assert!(!right.to_nfa().is_in_lang(&[2], false));
}

#[test]
fn empty_segments_and_elided_epsilon_segments_are_distinct() {
	let aut = fixture(
		5,
		&[0],
		&[4],
		&[
			(0, EPSILON, 1),
			(0, EPSILON, 2),
			(1, EPSILON, 4),
			(2, EPSILON, 3),
		],
	);
	let counted = noodlify_mult_eps(&aut, &[EPSILON].into(), false);
	assert_eq!(counted, [Vec::new()]);
	let empty_enabled = noodlify(&aut, EPSILON, true);
	assert!(empty_enabled.iter().any(|noodle| {
		noodle
			.iter()
			.any(|segment| segment.to_nfa().is_lang_empty())
	}));
	assert!(
		empty_enabled
			.iter()
			.any(|noodle| noodle.iter().all(NoodleSegment::is_epsilon_only))
	);
	let no_states = noodlify(&Nfa::new(), EPSILON, true);
	assert_eq!(no_states.len(), 1);
	assert!(no_states[0][0].to_nfa().is_lang_empty());
}

#[test]
fn lazy_orders_follow_the_completed_routes_and_seed() {
	let aut = fixture(
		9,
		&[0],
		&[8],
		&[
			(0, 1, 1),
			(0, 2, 2),
			(2, 2, 3),
			(0, 3, 4),
			(4, 3, 5),
			(5, 3, 6),
			(1, EPSILON, 7),
			(3, EPSILON, 7),
			(6, EPSILON, 7),
			(7, 4, 8),
		],
	);
	let first_words = |noodles: Vec<Noodle>| {
		noodles
			.into_iter()
			.map(|noodle| {
				let segment = noodle[0].to_nfa();
				[vec![1], vec![2, 2], vec![3, 3, 3]]
					.into_iter()
					.find(|word| segment.is_in_lang(word, false))
					.unwrap()
			})
			.collect::<Vec<_>>()
	};
	let lazy = |order| first_words(noodlify_lazy(aut.clone(), EPSILON, false, order).collect());
	let eager = first_words(noodlify(&aut, EPSILON, false));
	assert_eq!(lazy(NoodleOrder::Forward), eager);
	assert_eq!(
		lazy(NoodleOrder::Reverse),
		eager.into_iter().rev().collect::<Vec<_>>()
	);
	assert_eq!(
		lazy(NoodleOrder::SmallestFirst),
		[vec![1], vec![2, 2], vec![3, 3, 3]]
	);
	assert_eq!(
		lazy(NoodleOrder::LargestFirst),
		[vec![3, 3, 3], vec![2, 2], vec![1]]
	);
	assert_eq!(lazy(NoodleOrder::Random(24)), lazy(NoodleOrder::Random(24)));
}

#[test]
fn equation_overloads_mutate_the_documented_operands() {
	let two_alternatives = fixture(4, &[0, 1], &[2, 3], &[(0, 1, 2), (1, 2, 3)]);
	let rhs = Nfa::from_word(&[1]);
	let mut reference = two_alternatives.clone();
	assert_eq!(
		noodlify_for_equation(&mut [&mut reference], &rhs, false, EquationReduction::None).len(),
		1
	);
	assert_eq!((reference.initial.len(), reference.final_.len()), (1, 1));
	let mut raw = two_alternatives.clone();
	assert_eq!(
		noodlify_for_equation_raw_lazy(
			&mut [&mut raw],
			&rhs,
			false,
			EquationReduction::None,
			NoodleOrder::Forward,
		)
		.count(),
		1
	);
	assert_eq!((raw.initial.len(), raw.final_.len()), (2, 2));
	assert_eq!(
		noodlify_for_equation_raw(
			&mut [&mut raw],
			&rhs,
			false,
			EquationReduction::Bidirectional
		)
		.len(),
		1
	);
	assert_eq!((raw.initial.len(), raw.final_.len()), (1, 1));
	let first = Rc::new(RefCell::new(two_alternatives));
	let lhs = [Rc::clone(&first)];
	let rhs = Rc::new(RefCell::new(rhs));
	assert_eq!(
		noodlify_for_equation_ptr(&lhs, &rhs, false, EquationReduction::None).len(),
		1
	);
	assert_eq!(
		(first.borrow().initial.len(), first.borrow().final_.len()),
		(2, 2)
	);
	let repeated = [Rc::clone(&first), Rc::clone(&first)];
	let mut noodles = noodlify_for_equation_mult_eps_lazy(
		&repeated,
		&repeated,
		false,
		EquationReduction::Bidirectional,
		NoodleOrder::Forward,
	);
	assert_eq!(
		(first.borrow().initial.len(), first.borrow().final_.len()),
		(1, 1)
	);
	assert!(noodles.next().is_some());
}

#[test]
fn interval_segments_keep_wide_labels_and_split_delimiter_heads() {
	let wide = Interval::new(1, 1_000_000);
	let eps = [EPSILON - 3, EPSILON - 2].into();
	let mut aut = NfaIntv::with_states(3);
	aut.initial.insert(0);
	aut.final_.insert(2);
	aut.delta.add(0, wide, 1);
	aut.delta.add(1, Interval::new(EPSILON - 3, EPSILON - 2), 2);
	let seg = Segmentation::new(&aut, &eps);
	assert_eq!(seg.get_epsilon_transitions(1).len(), 2);
	let noodles = noodlify_mult_eps(&aut, &eps, false);
	assert_eq!((noodles.len(), noodles[0].len()), (1, 1));
	let first = noodles[0][0].0.to_nfa();
	assert_eq!(first.delta.state_post(0).entries()[0].interval, wide);
	assert!(first.delta.state_post(0).entries()[0].targets.contains(1));
}

#[test]
fn interval_transducer_noodles_keep_copy_correlation_over_wide_labels() {
	let mut transducer = NftIntv::with_states(1, 2);
	transducer.initial.insert(0);
	transducer.final_.insert(0);
	let wide = Interval::new(1, 1_000_000);
	transducer.add_transition(0, wide, 0);
	let mut operand = NfaIntv::with_states(2);
	operand.initial.insert(0);
	operand.final_.insert(1);
	operand.add_transition(0, wide, 1);
	let operand = Rc::new(RefCell::new(operand));
	let result = noodlify_for_transducer_intv(
		&transducer,
		std::slice::from_ref(&operand),
		std::slice::from_ref(&operand),
		true,
		true,
	)
	.unwrap();
	assert_eq!((result.len(), result[0].len()), (1, 1));
	let element = &result[0][0];
	assert_eq!((element.input_index, element.output_index), (0, 0));
	assert!(
		element
			.transducer
			.is_in_lang_by_levels(
				&[vec![934_800], vec![934_800]],
				false,
				JumpMode::RepeatSymbol,
				true
			)
			.unwrap()
	);
	assert!(
		!element
			.transducer
			.is_in_lang_by_levels(
				&[vec![934_800], vec![934_801]],
				false,
				JumpMode::RepeatSymbol,
				true
			)
			.unwrap()
	);
}

/// One trimmer serves all final states of a segment, so nothing of an earlier call may leak into a later one.
#[test]
fn final_trimmer_repeats_trim_for_every_final_state() {
	fn posts<A: SegmentAutomaton>(aut: &A) -> Vec<(State, Symbol, Symbol, Vec<State>)> {
		let mut posts = Vec::new();
		for state in 0..aut.num_states() as State {
			aut.for_each_post(state, |lo, hi, targets| {
				posts.push((state, lo, hi, targets.to_vec()));
			});
		}
		posts
	}
	fn check<A: SegmentAutomaton>(aut: &A, with_final: impl Fn(State) -> A) {
		let mut trimmer = trimmer::FinalTrimmer::new(aut);
		let states = aut.num_states() as State;
		for fin in (0..states).chain((0..states).rev()) {
			let mut expected = with_final(fin);
			let renaming = expected.trim_between(None, None).1;
			expected.trim();
			let result = trimmer.trim(aut, fin);
			assert_eq!(posts(&result), posts(&expected));
			assert_eq!(result.initial().as_slice(), expected.initial().as_slice());
			assert_eq!(result.final_().as_slice(), expected.final_().as_slice());
			assert_eq!(result.num_states(), expected.num_states());
			assert_eq!(trimmer.renaming(), renaming);
			assert_eq!(trimmer.kept().len(), expected.num_states());
		}
	}
	let mut random = 1u32;
	let mut below = |bound: u32| {
		random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
		(random >> 16) % bound
	};
	for _ in 0..200 {
		let states = 1 + below(12);
		let mut aut = Nfa::with_states(states as usize);
		for _ in 0..=below(3) {
			aut.initial.insert(below(states));
		}
		for _ in 0..below(2 * states) {
			aut.delta.add(below(states), below(3), below(states));
		}
		check(&aut, |fin| Nfa {
			final_: [fin].into_iter().collect(),
			..aut.clone()
		});
		let intervals = NfaIntv::from_nfa(&aut);
		check(&intervals, |fin| NfaIntv {
			final_: [fin].into_iter().collect(),
			..intervals.clone()
		});
	}
}
