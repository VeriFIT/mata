use std::collections::HashMap;

use crate::ops::nft_alphabet::{Alphabet, EnumAlphabet, OnTheFlyAlphabet};
use crate::ta::{
	Delta, Error, RankedAlphabet, Ta, TransducerTransition, Transition, Tree, TreeTransducer,
};
use crate::{SmallStateSet, State};

use super::*;

fn states(values: &[State]) -> SmallStateSet {
	SmallStateSet::from_sorted(values)
}

fn leaf(symbol: u32) -> Tree {
	Tree::leaf(symbol)
}

fn sample() -> Ta {
	let mut aut = Ta::with_states(4, RankedAlphabet::new()).unwrap();
	aut.final_.insert(2);
	for rule in [
		Transition::nullary(0, 0),
		Transition::nullary(0, 1),
		Transition::nullary(1, 1),
		Transition::new(2, vec![0, 1], 2),
		Transition::new(2, vec![1, 0], 3),
		Transition::new(3, vec![2], 2),
		Transition::nullary(4, 3),
	] {
		aut.add_transition(rule).unwrap();
	}
	aut
}

#[test]
fn ranked_storage_preserves_children_and_errors() {
	let mut ranks = RankedAlphabet::new();
	assert!(ranks.add(7, 2).unwrap());
	assert!(!ranks.add(7, 2).unwrap());
	assert_eq!(
		ranks.add(7, 3).unwrap_err().to_string(),
		"ranked alphabet: symbol 7 has arity 2, not 3"
	);
	assert_eq!(ranks.len(), 1);
	assert_eq!(
		Delta::default()
			.add(Transition::nullary(0, State::MAX))
			.unwrap_err(),
		Error::StateOverflow
	);
	let mut aut = sample();
	assert!(!aut.add_transition(Transition::nullary(0, 0)).unwrap());
	assert_eq!(
		aut.add_transition(Transition::new(0, vec![0], 0))
			.unwrap_err()
			.to_string(),
		"ranked alphabet: symbol 0 has arity 0, not 1"
	);
	assert!(!aut.is_deterministic());
	let mut tt = TreeTransducer::new(
		RankedAlphabet::from_pairs([(0, 0)]).unwrap(),
		RankedAlphabet::new(),
	);
	assert_eq!(
		tt.add_transition(TransducerTransition::new(0, vec![0], 1, 0))
			.unwrap_err(),
		Error::TransducerRank
	);
	assert!(tt.delta.is_empty());
	assert_eq!(
		reduce_by_simulation(&sample(), SimulationDirection::Upward).unwrap_err(),
		Error::Unsupported("upward simulation alone is not a sound tree automaton reduction")
	);
}

#[test]
fn evaluation_handles_order_repetition_depth_and_bad_ranks() {
	let aut = sample();
	assert_eq!(aut.evaluate(&leaf(0)).unwrap(), states(&[0, 1]));
	assert_eq!(aut.evaluate(&leaf(1)).unwrap(), states(&[1]));
	assert_eq!(
		aut.evaluate(&Tree::new(2, vec![leaf(0), leaf(1)])).unwrap(),
		states(&[2])
	);
	assert_eq!(
		aut.evaluate(&Tree::new(2, vec![leaf(1), leaf(1)])).unwrap(),
		states(&[])
	);
	assert_eq!(
		aut.evaluate(&Tree::new(2, vec![leaf(1), leaf(0)])).unwrap(),
		states(&[3])
	);
	assert_eq!(
		aut.evaluate(&Tree::new(2, vec![leaf(0), leaf(0)])).unwrap(),
		states(&[2, 3])
	);
	assert_eq!(aut.evaluate(&leaf(99)).unwrap(), states(&[]));
	assert_eq!(
		aut.evaluate(&Tree::new(2, vec![leaf(0)])).unwrap(),
		states(&[])
	);
	let mut deep = Tree::new(2, vec![leaf(0), leaf(0)]);
	for _ in 0..512 {
		deep = Tree::new(3, vec![deep]);
	}
	assert!(aut.accepts(&deep).unwrap());
	let copied = deep.clone();
	assert_eq!(deep, copied);
}

#[test]
fn emptiness_has_a_verifiable_witness() {
	let mut empty = Ta::default();
	assert!(empty.is_lang_empty().unwrap());
	assert!(empty.accepted_tree().unwrap().is_none());
	let witness = sample().accepted_tree().unwrap().unwrap();
	assert_eq!(witness, Tree::new(2, vec![leaf(0), leaf(0)]));
	assert!(sample().accepts(&witness).unwrap());
	empty.add_state_with_id(3).unwrap();
	empty.final_.insert(3);
	assert!(empty.is_lang_empty().unwrap());
	assert!(empty.accepted_tree().unwrap().is_none());
}

#[test]
fn determinization_and_trim_preserve_evaluation() {
	let trees = [
		leaf(0),
		leaf(1),
		leaf(4),
		Tree::new(2, vec![leaf(1), leaf(0)]),
		Tree::new(2, vec![leaf(1), leaf(1)]),
		Tree::new(3, vec![leaf(0)]),
	];
	let det = sample().determinize().unwrap();
	assert!(det.is_deterministic());
	assert_eq!(det.num_of_states(), 5);
	for tree in &trees {
		assert_eq!(det.accepts(tree).unwrap(), sample().accepts(tree).unwrap());
	}
	let mut trim = sample();
	let renaming = trim.trim_with_renaming().unwrap();
	assert_eq!(renaming, [0, 1, 2, State::MAX]);
	trim.final_.clear();
	assert_eq!(trim.trim_with_renaming().unwrap(), [State::MAX; 3]);
	assert_eq!(trim.num_of_states(), 0);
}

#[test]
fn inclusion_and_products_agree_on_a_witness() {
	let smaller = sample();
	let mut bigger = smaller.clone();
	assert!(is_included(&smaller, &bigger).unwrap());
	assert!(
		inclusion_counterexample(&smaller, &bigger)
			.unwrap()
			.is_none()
	);
	bigger.final_.clear();
	assert!(!is_included(&smaller, &bigger).unwrap());
	let tree = inclusion_counterexample(&smaller, &bigger)
		.unwrap()
		.unwrap();
	assert!(smaller.accepts(&tree).unwrap());
	assert!(!bigger.accepts(&tree).unwrap());
	let product = intersection(&smaller, &bigger).unwrap();
	assert!(product.is_lang_empty().unwrap());
	let product = intersection(&smaller, &sample()).unwrap();
	for tree in [
		leaf(0),
		Tree::new(2, vec![leaf(0), leaf(1)]),
		Tree::new(2, vec![leaf(1), leaf(1)]),
	] {
		assert_eq!(
			product.accepts(&tree).unwrap(),
			smaller.accepts(&tree).unwrap()
		);
	}
}

#[test]
fn simulations_and_reductions_have_expected_relations() {
	let aut = sample();
	let down = compute_simulation(&aut, SimulationDirection::Downward).unwrap();
	assert!(!down.get(0, 2));
	let mut directed = Ta::default();
	for rule in [
		Transition::nullary(0, 0),
		Transition::nullary(0, 1),
		Transition::nullary(1, 1),
		Transition::new(2, vec![0], 0),
		Transition::new(2, vec![1], 1),
	] {
		directed.add_transition(rule).unwrap();
	}
	let relation = compute_simulation(&directed, SimulationDirection::Downward).unwrap();
	assert!(relation.get(0, 1));
	assert!(!relation.get(1, 0));
	let up = compute_simulation(&aut, SimulationDirection::Upward).unwrap();
	assert!(up.get(2, 2));
	assert!(!up.get(0, 2));
	for reduced in [
		reduce_by_simulation(&aut, SimulationDirection::Downward).unwrap(),
		reduce_by_composed_simulation(&aut).unwrap(),
	] {
		assert!(is_included(&aut, &reduced).unwrap());
		assert!(is_included(&reduced, &aut).unwrap());
	}
}

#[test]
fn predicate_and_bounded_abstractions_are_quotients() {
	let subject = sample();
	for abstracted in [
		collapse_by_height(&subject, 0).unwrap(),
		collapse_by_height(&subject, 2).unwrap(),
	] {
		assert!(abstracted.is_deterministic());
		assert!(is_included(&subject, &abstracted).unwrap());
	}
	let collapsed = collapse_by_predicates(&subject, &[], false).unwrap();
	assert!(collapsed.is_deterministic());
	assert!(is_included(&subject, &collapsed).unwrap());
	let accepted = subject.accepted_tree().unwrap().unwrap();
	assert!(
		collapse_by_predicates(&subject, &[&subject], true)
			.unwrap()
			.accepts(&accepted)
			.unwrap()
	);
}

#[test]
fn transducer_apply_and_invert_swap_only_the_tracks() {
	let input = sample();
	let mut transducer = TreeTransducer::new(RankedAlphabet::new(), RankedAlphabet::new());
	for rule in input.delta.iter() {
		transducer
			.add_transition(TransducerTransition::new(
				rule.symbol,
				rule.children.clone(),
				rule.symbol + 10,
				rule.target,
			))
			.unwrap();
	}
	transducer.final_.insert(2);
	assert!(transducer.delta.input_alphabet().is_compatible(3, 1));
	assert!(transducer.delta.output_alphabet().is_compatible(13, 1));
	assert!(transducer.delta.output_alphabet().is_compatible(14, 0));
	let output = transducer.apply(&input).unwrap();
	assert_eq!(output.delta.alphabet(), transducer.delta.output_alphabet());
	assert!(
		output
			.accepts(&Tree::new(
				13,
				vec![Tree::new(12, vec![leaf(10), leaf(11)])]
			))
			.unwrap()
	);
	let inverse = transducer.invert().unwrap();
	assert_eq!(
		inverse.delta.input_alphabet(),
		transducer.delta.output_alphabet()
	);
	let restored = inverse.apply(&output).unwrap();
	assert!(is_included(&restored, &input).unwrap());
	assert!(is_included(&input, &restored).unwrap());
}

#[test]
fn explicit_builders_roundtrip_names_and_validate_errors() {
	let text = "@TA-explicit\n%Alphabet-auto\n%Final accept\na -> accept\n\"a,b\" ->accept\nf(accept,other)->accept\n";
	let mut alphabet = Alphabet::OnTheFly(OnTheFlyAlphabet::default());
	let aut = builder::parse_from_mata(text, Some(&mut alphabet), None).unwrap();
	assert!(aut.accepts(&leaf(0)).unwrap());
	assert!(aut.accepts(&leaf(1)).unwrap());
	assert!(!aut.accepts(&Tree::new(2, vec![leaf(0), leaf(0)])).unwrap());
	let printed = aut.print_to_mata_with_alphabet(&alphabet).unwrap();
	assert!(printed.contains("\"a,b\" -> q0\nf (q0,q1) -> q0\n"));
	let named = builder::parse_from_mata(&printed, Some(&mut alphabet), None).unwrap();
	assert_eq!(named.print_to_mata(), aut.print_to_mata());
	let roundtrip =
		builder::parse_from_mata(&aut.print_to_mata(), Some(&mut Alphabet::Int), None).unwrap();
	assert_eq!(roundtrip.print_to_mata(), aut.print_to_mata());
	assert!(
		builder::parse_from_mata("@TA-explicit\nf()->r\n", None, None)
			.unwrap_err()
			.to_string()
			.contains("TA transition 0")
	);
	assert!(builder::parse_from_mata("@TA-explicit\nf(a)->r\nf(a,b)->r\n", None, None).is_err());
	let mut state_names = HashMap::from([("a".to_owned(), 4)]);
	let error = builder::parse_from_mata(
		"@TA-explicit\nx->a\n",
		Some(&mut Alphabet::Int),
		Some(&mut state_names),
	)
	.unwrap_err();
	assert!(matches!(error, Error::Parse(_)));

	let tt = transducer_builder::parse_from_mata(
		"@TT-explicit\n%Initial inert\n%Final q\na->b:q\nf(q)->g:q\n",
		Some(&mut Alphabet::OnTheFly(OnTheFlyAlphabet::default())),
		None,
	)
	.unwrap();
	assert_eq!(tt.num_of_states(), 2);
	assert!(tt.apply(&sample()).unwrap().is_lang_empty().unwrap());
	assert!(
		transducer_builder::parse_from_mata("@TT-explicit\na:b->c:q\n", None, None)
			.unwrap_err()
			.to_string()
			.contains("invalid left-hand side")
	);
	assert!(
		transducer_builder::parse_from_mata("@TT-explicit\n%Other q\n", None, None)
			.unwrap_err()
			.to_string()
			.contains("unsupported TT directive")
	);
	assert_eq!(
		builder::Alphabet::Enum(EnumAlphabet::new([0]))
			.translate_symb("0")
			.unwrap(),
		0
	);
}
