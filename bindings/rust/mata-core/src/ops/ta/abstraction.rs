use std::collections::BTreeMap;

use crate::State;
use crate::ta::{Error, Ta, Transition, state_from_index};

use super::product::{bottom_up_product, rules};
use super::simulation::contexts;

/// Merges states of the trimmed determinized subject with equal residual-predicate fingerprints.
/// If `whole_languages` is true, the fingerprints count only final predicate states. The quotient
/// overapproximates the subject and preserves its ranked alphabet.
///
/// # Errors
///
/// If an operand is invalid or the construction exhausts state or fingerprint IDs.
pub fn collapse_by_predicates(
	subject: &Ta,
	predicates: &[&Ta],
	whole_languages: bool,
) -> Result<Ta, Error> {
	for predicate in predicates {
		predicate.validate()?;
	}
	let mut input = subject.clone();
	input.trim()?;
	let mut dfa = input.determinize()?;
	dfa.trim()?;
	if dfa.num_of_states() == 0 {
		return Ok(dfa);
	}

	let subject_rules = rules(&dfa);
	let mut fingerprints = vec![Vec::new(); dfa.num_of_states()];
	let mut offset = 0usize;
	for predicate in predicates {
		let next_offset =
			offset
				.checked_add(predicate.num_of_states())
				.ok_or(Error::Unsupported(
					"collapse_by_predicates: predicate state index overflow",
				))?;
		if predicate.num_of_states() != 0 {
			bottom_up_product(
				&subject_rules,
				&rules(predicate),
				&mut fingerprints,
				|fingerprints, _, (left, right)| {
					if !whole_languages || predicate.final_.contains(right) {
						fingerprints[left as usize].push(offset + right as usize);
					}
					Ok(())
				},
				|_, _, _, _| Ok(()),
			)?;
		}
		offset = next_offset;
	}
	let mut renumbering = BTreeMap::new();
	let mut blocks = Vec::with_capacity(fingerprints.len());
	for mut fingerprint in fingerprints {
		fingerprint.sort_unstable();
		let next = state_from_index(renumbering.len())?;
		blocks.push(*renumbering.entry(fingerprint).or_insert(next));
	}
	quotient_by_blocks(&dfa, &blocks, renumbering.len())
}

/// Merges states with equal accepting one-hole contexts up to the given height. At height zero, only
/// finality is distinguished. The subject is determinized and trimmed first.
///
/// # Errors
///
/// If the subject is invalid or the construction exhausts state IDs.
pub fn collapse_by_height(subject: &Ta, height: usize) -> Result<Ta, Error> {
	let mut dfa = subject.determinize()?;
	dfa.trim()?;
	let states = dfa.num_of_states();
	if states == 0 {
		return Ok(dfa);
	}
	let by_child = contexts(&dfa);
	let mixed = !dfa.final_.is_empty() && dfa.final_.len() != states;
	let mut blocks = if mixed {
		(0..states)
			.map(|state| State::from(dfa.final_.contains(state as State)))
			.collect()
	} else {
		vec![0; states]
	};
	let mut count = 1 + usize::from(mixed);
	let mut refined = vec![0; states];
	for _ in 0..height {
		let mut renumbering = BTreeMap::new();
		for (state, contexts) in by_child.iter().enumerate() {
			let mut signatures: Vec<_> = contexts
				.iter()
				.map(|&(rule, hole)| {
					let siblings: Vec<_> = rule.children[..hole]
						.iter()
						.chain(&rule.children[hole + 1..])
						.map(|&child| blocks[child as usize])
						.collect();
					(rule.symbol, hole, siblings, blocks[rule.target as usize])
				})
				.collect();
			signatures.sort_unstable();
			signatures.dedup();
			let next = state_from_index(renumbering.len())?;
			refined[state] = *renumbering
				.entry((blocks[state], signatures))
				.or_insert(next);
		}
		std::mem::swap(&mut blocks, &mut refined);
		let new_count = renumbering.len();
		if count == new_count {
			break;
		}
		count = new_count;
	}
	quotient_by_blocks(&dfa, &blocks, count)
}

pub(super) fn quotient_by_blocks(aut: &Ta, blocks: &[State], count: usize) -> Result<Ta, Error> {
	let mut quotient = Ta::with_states(count, aut.delta.alphabet().clone())?;
	for &state in &aut.final_ {
		quotient.final_.insert(blocks[state as usize]);
	}
	for rule in aut.delta.iter() {
		quotient.delta.add(Transition::new(
			rule.symbol,
			rule.children
				.iter()
				.map(|&child| blocks[child as usize])
				.collect(),
			blocks[rule.target as usize],
		))?;
	}
	quotient.trim()?;
	Ok(quotient)
}
