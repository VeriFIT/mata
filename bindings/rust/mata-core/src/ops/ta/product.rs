use std::collections::{BTreeMap, HashMap};

use crate::ta::{Error, Ta, TransducerTransition, Transition, TreeTransducer, state_from_index};
use crate::{SmallStateSet, State, Symbol};

#[derive(Clone, Copy)]
pub(super) struct Rule<'a> {
	input: Symbol,
	output: Symbol,
	children: &'a [State],
	target: State,
}

pub(super) fn rules(aut: &Ta) -> Vec<Rule<'_>> {
	aut.delta
		.iter()
		.map(|rule| Rule {
			input: rule.symbol,
			output: rule.symbol,
			children: &rule.children,
			target: rule.target,
		})
		.collect()
}

/// The trimmed intersection of two ranked tree automata. Keeps the left alphabet.
///
/// # Errors
///
/// If either operand is invalid or the product exhausts state IDs.
pub fn intersection(left: &Ta, right: &Ta) -> Result<Ta, Error> {
	left.validate()?;
	right.validate()?;
	let mut result = Ta::new(left.delta.alphabet().clone());
	build_product(
		&mut result,
		&rules(left),
		&rules(right),
		&left.final_,
		&right.final_,
	)?;
	Ok(result)
}

impl TreeTransducer {
	/// Swaps the input and output tracks, preserving all states and child positions.
	///
	/// # Errors
	///
	/// If the transducer is invalid.
	pub fn invert(&self) -> Result<Self, Error> {
		self.validate()?;
		let mut result = Self::with_states(
			self.num_of_states(),
			self.delta.output_alphabet().clone(),
			self.delta.input_alphabet().clone(),
		)?;
		result.final_ = self.final_.clone();
		for rule in self.delta.iter() {
			result.delta.add(TransducerTransition::new(
				rule.output_symbol,
				rule.children.clone(),
				rule.input_symbol,
				rule.target,
			))?;
		}
		Ok(result)
	}

	/// Computes the trimmed output language for the given tree automaton.
	///
	/// # Errors
	///
	/// If either operand is invalid or the product exhausts state IDs.
	pub fn apply(&self, input: &Ta) -> Result<Ta, Error> {
		self.validate()?;
		input.validate()?;
		let transducer_rules: Vec<_> = self
			.delta
			.iter()
			.map(|rule| Rule {
				input: rule.input_symbol,
				output: rule.output_symbol,
				children: &rule.children,
				target: rule.target,
			})
			.collect();
		let mut result = Ta::new(self.delta.output_alphabet().clone());
		build_product(
			&mut result,
			&rules(input),
			&transducer_rules,
			&input.final_,
			&self.final_,
		)?;
		Ok(result)
	}
}

fn build_product(
	result: &mut Ta,
	left: &[Rule<'_>],
	right: &[Rule<'_>],
	left_final: &SmallStateSet,
	right_final: &SmallStateSet,
) -> Result<(), Error> {
	bottom_up_product(
		left,
		right,
		result,
		|result, id, (left, right)| {
			result.add_state_with_id(id)?;
			if left_final.contains(left) && right_final.contains(right) {
				result.final_.push_back(id);
			}
			Ok(())
		},
		|result, rule, children, target| {
			result
				.delta
				.add(Transition::new(rule.output, children.to_vec(), target))?;
			Ok(())
		},
	)?;
	result.trim()
}

type Pair = (State, State);
type Requirement = (Symbol, usize, usize, State);

struct Product<'a, T, F> {
	indices: HashMap<Pair, State>,
	states: Vec<Pair>,
	out: &'a mut T,
	on_pair: F,
}

impl<T, F: FnMut(&mut T, State, Pair) -> Result<(), Error>> Product<'_, T, F> {
	fn discover(&mut self, pair: Pair) -> Result<State, Error> {
		use std::collections::hash_map::Entry;
		match self.indices.entry(pair) {
			Entry::Occupied(known) => Ok(*known.get()),
			Entry::Vacant(entry) => {
				let id = state_from_index(self.states.len())?;
				entry.insert(id);
				self.states.push(pair);
				(self.on_pair)(self.out, id, pair)?;
				Ok(id)
			}
		}
	}
}

/// Emits a rule pair when all its ordered child pairs have a common input tree.
pub(super) fn bottom_up_product<T>(
	left_rules: &[Rule<'_>],
	right_rules: &[Rule<'_>],
	out: &mut T,
	on_pair: impl FnMut(&mut T, State, Pair) -> Result<(), Error>,
	mut on_rule: impl FnMut(&mut T, Rule<'_>, &[State], State) -> Result<(), Error>,
) -> Result<(), Error> {
	let mut left_by_child = HashMap::<State, Vec<(usize, usize)>>::new();
	let mut right_by_requirement = HashMap::<Requirement, Vec<usize>>::new();
	let mut left_nullary = BTreeMap::<Symbol, Vec<usize>>::new();
	let mut right_nullary = HashMap::<Symbol, Vec<usize>>::new();
	for (id, rule) in left_rules.iter().enumerate() {
		if rule.children.is_empty() {
			left_nullary.entry(rule.input).or_default().push(id);
		}
		for (position, &child) in rule.children.iter().enumerate() {
			left_by_child.entry(child).or_default().push((id, position));
		}
	}
	for (id, rule) in right_rules.iter().enumerate() {
		if rule.children.is_empty() {
			right_nullary.entry(rule.input).or_default().push(id);
		}
		for (position, &child) in rule.children.iter().enumerate() {
			right_by_requirement
				.entry((rule.input, rule.children.len(), position, child))
				.or_default()
				.push(id);
		}
	}

	let mut product = Product {
		indices: HashMap::new(),
		states: Vec::new(),
		out,
		on_pair,
	};
	for (symbol, left_ids) in left_nullary {
		if let Some(right_ids) = right_nullary.get(&symbol) {
			for left_id in left_ids {
				for &right_id in right_ids {
					let (left, right) = (left_rules[left_id], right_rules[right_id]);
					let target = product.discover((left.target, right.target))?;
					on_rule(product.out, right, &[], target)?;
				}
			}
		}
	}

	let mut pending: HashMap<(usize, usize), usize> = HashMap::new();
	let mut tuple = Vec::new();
	let mut next = 0;
	while next < product.states.len() {
		let (left_state, right_state) = product.states[next];
		if let Some(occurrences) = left_by_child.get(&left_state) {
			for &(left_id, position) in occurrences {
				let left = left_rules[left_id];
				let key = (left.input, left.children.len(), position, right_state);
				let Some(matches) = right_by_requirement.get(&key) else {
					continue;
				};
				for &right_id in matches {
					let right = right_rules[right_id];
					let children = || {
						left.children
							.iter()
							.copied()
							.zip(right.children.iter().copied())
					};
					let missing = pending.entry((left_id, right_id)).or_insert_with(|| {
						children()
							.filter(|pair| {
								product
									.indices
									.get(pair)
									.is_none_or(|&known| known as usize >= next)
							})
							.count()
					});
					// The same child pair may occupy several positions. Each is counted down separately.
					*missing -= 1;
					if *missing == 0 {
						tuple.clear();
						tuple.extend(children().map(|pair| product.indices[&pair]));
						let target = product.discover((left.target, right.target))?;
						on_rule(product.out, right, &tuple, target)?;
					}
				}
			}
		}
		next += 1;
	}
	Ok(())
}
