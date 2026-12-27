use std::collections::BTreeMap;
use std::ops::ControlFlow;

use crate::ta::{Error, Ta, Transition, Tree, build_tree};
use crate::{SmallStateSet, State, Symbol};

/// Tests ranked tree language inclusion by a bottom-up antichain search.
///
/// # Errors
///
/// If either operand is invalid.
pub fn is_included(smaller: &Ta, bigger: &Ta) -> Result<bool, Error> {
	Ok(search(smaller, bigger, false)?.is_continue())
}

/// Returns a tree accepted by `smaller` and rejected by `bigger`, if one exists.
///
/// # Errors
///
/// If either operand is invalid.
pub fn inclusion_counterexample(smaller: &Ta, bigger: &Ta) -> Result<Option<Tree>, Error> {
	Ok(search(smaller, bigger, true)?.break_value().flatten())
}

struct Node {
	state: State,
	states: SmallStateSet,
	signature: u64,
	dominated: bool,
}

struct Step {
	symbol: Symbol,
	children: Vec<usize>,
}

struct Search<'a> {
	smaller_final: &'a SmallStateSet,
	bigger_final: &'a SmallStateSet,
	bigger_rules: BTreeMap<Symbol, Vec<&'a Transition>>,
	nodes: Vec<Node>,
	steps: Option<Vec<Step>>,
	worklist: Vec<usize>,
	antichain: Vec<Vec<usize>>,
}

impl Search<'_> {
	fn visit(&mut self, rule: &Transition, children: &[usize]) -> ControlFlow<Option<Tree>> {
		let mut states = SmallStateSet::new();
		if children
			.iter()
			.all(|&child| !self.nodes[child].states.is_empty())
			&& let Some(rules) = self.bigger_rules.get(&rule.symbol)
		{
			for bigger in rules {
				if children.len() == bigger.children.len()
					&& children
						.iter()
						.zip(&bigger.children)
						.all(|(&child, &state)| self.nodes[child].states.contains(state))
					&& states.last() != Some(&bigger.target)
				{
					states.push_back(bigger.target);
				}
			}
		}
		if self.smaller_final.contains(rule.target)
			&& states
				.iter()
				.all(|&state| !self.bigger_final.contains(state))
		{
			return ControlFlow::Break(self.steps.as_ref().map(|steps| {
				let root = steps.len();
				build_tree(
					root,
					|id| {
						if id == root {
							(rule.symbol, children)
						} else {
							(steps[id].symbol, &steps[id].children)
						}
					},
					|&child| child,
				)
			}));
		}

		let signature = states
			.iter()
			.fold(0, |bits, &state| bits | 1 << (state % 64));
		let active = &mut self.antichain[rule.target as usize];
		if active.iter().any(|&id| {
			let node = &self.nodes[id];
			node.signature & !signature == 0 && subset(&node.states, &states)
		}) {
			return ControlFlow::Continue(());
		}
		active.retain(|&id| {
			let node = &mut self.nodes[id];
			if signature & !node.signature == 0 && subset(&states, &node.states) {
				node.dominated = true;
				node.states = SmallStateSet::new();
				false
			} else {
				true
			}
		});
		let id = self.nodes.len();
		self.nodes.push(Node {
			state: rule.target,
			states,
			signature,
			dominated: false,
		});
		if let Some(steps) = &mut self.steps {
			steps.push(Step {
				symbol: rule.symbol,
				children: children.to_vec(),
			});
		}
		active.push(id);
		self.worklist.push(id);
		ControlFlow::Continue(())
	}
}

fn subset(left: &SmallStateSet, right: &SmallStateSet) -> bool {
	left.len() <= right.len() && left.iter().all(|&state| right.contains(state))
}

fn search(smaller: &Ta, bigger: &Ta, witness: bool) -> Result<ControlFlow<Option<Tree>>, Error> {
	smaller.validate()?;
	bigger.validate()?;
	if smaller.final_.is_empty() {
		return Ok(ControlFlow::Continue(()));
	}
	let mut search = Search {
		smaller_final: &smaller.final_,
		bigger_final: &bigger.final_,
		bigger_rules: BTreeMap::new(),
		nodes: Vec::new(),
		steps: witness.then(Vec::new),
		worklist: Vec::new(),
		antichain: vec![Vec::new(); smaller.num_of_states()],
	};
	let mut by_child = vec![Vec::new(); smaller.num_of_states()];
	for rule in bigger.delta.iter() {
		search
			.bigger_rules
			.entry(rule.symbol)
			.or_default()
			.push(rule);
	}
	for rule in smaller.delta.iter() {
		if rule.children.is_empty() {
			if let rejected @ ControlFlow::Break(_) = search.visit(rule, &[]) {
				return Ok(rejected);
			}
		} else {
			for &child in &rule.children {
				let rules: &mut Vec<&Transition> = &mut by_child[child as usize];
				if rules.last().is_none_or(|&last| !std::ptr::eq(last, rule)) {
					rules.push(rule);
				}
			}
		}
	}

	let mut expanded = vec![Vec::new(); smaller.num_of_states()];
	let mut tuples = Tuples::default();
	while let Some(node) = search.worklist.pop() {
		if search.nodes[node].dominated {
			continue;
		}
		let state = search.nodes[node].state as usize;
		let earlier: &mut Vec<usize> = &mut expanded[state];
		earlier.retain(|&id| !search.nodes[id].dominated);
		earlier.push(node);
		for &rule in &by_child[state] {
			if let rejected @ ControlFlow::Break(_) =
				tuples.expand(&mut search, &expanded, rule, node)
			{
				return Ok(rejected);
			}
			if search.nodes[node].dominated {
				break;
			}
		}
	}
	Ok(ControlFlow::Continue(()))
}

#[derive(Default)]
struct Tuples {
	selected: Vec<usize>,
	cursor: Vec<usize>,
}

impl Tuples {
	fn expand(
		&mut self,
		search: &mut Search<'_>,
		expanded: &[Vec<usize>],
		rule: &Transition,
		node: usize,
	) -> ControlFlow<Option<Tree>> {
		let state = search.nodes[node].state;
		if rule.children.iter().any(|&child| {
			expanded[child as usize]
				.iter()
				.all(|&id| search.nodes[id].dominated)
		}) {
			return ControlFlow::Continue(());
		}
		let arity = rule.children.len();
		self.selected.resize(arity, 0);
		self.cursor.resize(arity, 0);
		let same_state = &expanded[state as usize];
		// The newest expanded node occurs first at the anchor, also covering repeated child states.
		for (anchor, _) in rule
			.children
			.iter()
			.enumerate()
			.filter(|&(_, &child)| child == state)
		{
			self.cursor.fill(0);
			let mut position = 0;
			loop {
				if position == arity {
					search.visit(rule, &self.selected)?;
					if search.nodes[node].dominated {
						return ControlFlow::Continue(());
					}
					// Backtrack past a prefix that this visit just dominated.
					position = self
						.selected
						.iter()
						.position(|&id| search.nodes[id].dominated)
						.unwrap_or(arity - 1);
					self.cursor[position + 1..].fill(0);
					continue;
				}
				let child = rule.children[position];
				let choices = if position == anchor {
					std::slice::from_ref(&node)
				} else if child == state && position < anchor {
					&same_state[..same_state.len() - 1]
				} else {
					&expanded[child as usize]
				};
				if let Some(&next) = choices.get(self.cursor[position]) {
					self.cursor[position] += 1;
					if !search.nodes[next].dominated {
						self.selected[position] = next;
						position += 1;
					}
				} else {
					self.cursor[position] = 0;
					if position == 0 {
						break;
					}
					position -= 1;
				}
			}
		}
		ControlFlow::Continue(())
	}
}
