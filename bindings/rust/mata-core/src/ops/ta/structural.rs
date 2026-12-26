use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::ta::{Error, Ta, Transition, Tree, build_tree};
use crate::{SmallStateSet, SparseSet, State, Symbol};

fn into_small_state_set(mut states: SparseSet) -> SmallStateSet {
	states.sort();
	SmallStateSet::from_sorted(states.as_slice())
}

impl Ta {
	/// Returns the possible root states. Unknown symbols or incorrectly ranked trees have no run.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	pub fn evaluate(&self, tree: &Tree) -> Result<SmallStateSet, Error> {
		self.validate()?;
		let mut nullary_rules = Vec::new();
		let mut rules_by_first: Vec<Vec<_>> =
			(0..self.num_of_states()).map(|_| Vec::new()).collect();
		for rule in self.delta.iter() {
			if let Some((&first, _)) = rule.children.split_first() {
				rules_by_first[first as usize].push(rule);
			} else {
				nullary_rules.push(rule);
			}
		}

		let mut stack = vec![(tree, 0)];
		let mut values: Vec<SparseSet> = Vec::new();
		while let Some((node, next)) = stack.last_mut() {
			if *next == 0 && self.delta.alphabet().arity(node.symbol) != Some(node.children.len()) {
				return Ok(SmallStateSet::new());
			}
			if let Some(child) = node.children.get(*next) {
				*next += 1;
				stack.push((child, 0));
				continue;
			}
			let base = values.len() - node.children.len();
			let children = &values[base..];
			let mut states = SparseSet::new();
			if let Some((first, rest)) = children.split_first() {
				for state in first {
					for &rule in &rules_by_first[state as usize] {
						if rule.symbol != node.symbol || rule.children.len() != children.len() {
							continue;
						}
						if rest
							.iter()
							.zip(&rule.children[1..])
							.all(|(evaluated, &required)| evaluated.contains(required))
						{
							states.insert(rule.target);
						}
					}
				}
			} else {
				for &rule in &nullary_rules {
					if rule.symbol == node.symbol {
						states.insert(rule.target);
					}
				}
			}
			if states.is_empty() {
				return Ok(SmallStateSet::new());
			}
			values.truncate(base);
			values.push(states);
			stack.pop();
		}
		Ok(match values.pop() {
			Some(states) => into_small_state_set(states),
			None => SmallStateSet::new(),
		})
	}

	/// Tests whether any run on the tree ends in a final root state.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	pub fn accepts(&self, tree: &Tree) -> Result<bool, Error> {
		Ok(intersects(&self.evaluate(tree)?, &self.final_))
	}

	/// Tests whether no tree is accepted, without constructing a tree.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	pub fn is_lang_empty(&self) -> Result<bool, Error> {
		self.validate()?;
		Ok(self.final_.is_empty() || self.productivity().final_state.is_none())
	}

	/// Returns a witness when some tree is accepted.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	///
	/// # Panics
	///
	/// If the productivity analysis omits a generator for a state it marked productive.
	pub fn accepted_tree(&self) -> Result<Option<Tree>, Error> {
		self.validate()?;
		if self.final_.is_empty() {
			return Ok(None);
		}
		let Productivity {
			generators,
			final_state,
		} = self.productivity();
		Ok(final_state.map(|root| {
			build_tree(
				root,
				|state| {
					let rule = generators[state as usize].expect("productive witness state");
					(rule.symbol, rule.children.as_slice())
				},
				|&child| child,
			)
		}))
	}

	/// Tests whether each symbol and ordered child tuple has at most one target.
	#[must_use]
	pub fn is_deterministic(&self) -> bool {
		let mut seen = HashSet::with_capacity(self.delta.len());
		self.delta
			.iter()
			.all(|rule| seen.insert((rule.symbol, rule.children.as_slice())))
	}

	/// The reachable bottom-up subset construction. Only nonempty macrostates are represented.
	///
	/// # Errors
	///
	/// If the input is invalid or the construction exhausts state IDs.
	pub fn determinize(&self) -> Result<Self, Error> {
		self.determinize_with_subset_map().map(|(aut, _)| aut)
	}

	/// Determinizes and returns the original states of each new state, indexed by its ID.
	///
	/// # Errors
	///
	/// If the input is invalid or the construction exhausts state IDs.
	pub fn determinize_with_subset_map(&self) -> Result<(Self, Vec<SmallStateSet>), Error> {
		self.validate()?;
		let mut nullary = BTreeMap::<Symbol, SmallStateSet>::new();
		let mut internal = BTreeMap::<Symbol, Vec<_>>::new();
		for rule in self.delta.iter() {
			if rule.children.is_empty() {
				nullary
					.entry(rule.symbol)
					.or_default()
					.push_back(rule.target);
			} else {
				internal.entry(rule.symbol).or_default().push(rule);
			}
		}
		let mut construction = Determinization {
			result: Self::new(self.delta.alphabet().clone()),
			final_: &self.final_,
			sets: Vec::new(),
			index: HashMap::new(),
		};
		for (symbol, states) in nullary {
			construction.discover(symbol, &[], states)?;
		}

		let mut scratch = SubsetExpansion::default();
		let mut next = 0;
		while next < construction.sets.len() {
			for (&symbol, rules) in &internal {
				scratch.expand(symbol, rules, next, &mut construction)?;
			}
			next += 1;
		}
		Ok((construction.result, construction.sets))
	}

	/// Retains productive states reachable backwards from a final state, preserving their relative numbering.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	pub fn trim(&mut self) -> Result<(), Error> {
		self.trim_with_renaming().map(|_| ())
	}

	/// Trims the automaton and returns the compact ID of each old state, or [`State::MAX`] if removed.
	///
	/// # Errors
	///
	/// If the automaton is invalid.
	pub fn trim_with_renaming(&mut self) -> Result<Vec<State>, Error> {
		self.validate()?;
		let productivity = self.productivity();
		let productive = |state: State| productivity.generators[state as usize].is_some();
		let mut useful = vec![false; self.num_of_states()];
		let mut queue = VecDeque::new();
		for &state in &self.final_ {
			if productive(state) {
				useful[state as usize] = true;
				queue.push_back(state);
			}
		}
		while let Some(target) = queue.pop_front() {
			for rule in &self.delta[target] {
				if rule.children.iter().copied().all(productive) {
					for &child in &rule.children {
						if !std::mem::replace(&mut useful[child as usize], true) {
							queue.push_back(child);
						}
					}
				}
			}
		}
		let mut renaming = vec![State::MAX; useful.len()];
		let mut count = 0;
		for (mapped, keep) in renaming.iter_mut().zip(useful) {
			if keep {
				*mapped = count;
				count += 1;
			}
		}
		if count as usize == self.num_of_states() {
			return Ok(renaming);
		}
		let mut trimmed = Self::with_states(count as usize, self.delta.alphabet().clone())?;
		for &state in &self.final_ {
			let mapped = renaming[state as usize];
			if mapped != State::MAX {
				trimmed.final_.push_back(mapped);
			}
		}
		for rule in self.delta.iter() {
			let target = renaming[rule.target as usize];
			if target != State::MAX
				&& rule
					.children
					.iter()
					.all(|&child| renaming[child as usize] != State::MAX)
			{
				let children = rule
					.children
					.iter()
					.map(|&child| renaming[child as usize])
					.collect();
				trimmed
					.delta
					.add(Transition::new(rule.symbol, children, target))?;
			}
		}
		*self = trimmed;
		Ok(renaming)
	}

	fn productivity(&self) -> Productivity<'_> {
		let mut generators = vec![None; self.num_of_states()];
		let mut pending = Vec::new();
		let mut by_child = vec![Vec::new(); self.num_of_states()];
		let mut worklist = VecDeque::new();
		for rule in self.delta.iter() {
			if rule.children.is_empty() {
				visit_productive(rule, &mut generators, &mut worklist);
			} else {
				let id = pending.len();
				for &child in &rule.children {
					by_child[child as usize].push(id);
				}
				pending.push((rule, rule.children.len()));
			}
		}
		while let Some(child) = worklist.pop_front() {
			for &id in &by_child[child as usize] {
				let (rule, missing) = &mut pending[id];
				*missing -= 1;
				if *missing == 0 {
					visit_productive(rule, &mut generators, &mut worklist);
				}
			}
		}
		let final_state = self
			.final_
			.iter()
			.copied()
			.find(|&state| generators[state as usize].is_some());
		Productivity {
			generators,
			final_state,
		}
	}
}

fn intersects(left: &SmallStateSet, right: &SmallStateSet) -> bool {
	let (smaller, bigger) = if left.len() <= right.len() {
		(left, right)
	} else {
		(right, left)
	};
	smaller.iter().any(|&state| bigger.contains(state))
}

struct Productivity<'a> {
	generators: Vec<Option<&'a Transition>>,
	final_state: Option<State>,
}

fn visit_productive<'a>(
	rule: &'a Transition,
	generators: &mut [Option<&'a Transition>],
	worklist: &mut VecDeque<State>,
) {
	let generator = &mut generators[rule.target as usize];
	if generator.is_none() {
		*generator = Some(rule);
		worklist.push_back(rule.target);
	}
}

struct Determinization<'a> {
	result: Ta,
	final_: &'a SmallStateSet,
	sets: Vec<SmallStateSet>,
	index: HashMap<Vec<State>, State>,
}

impl Determinization<'_> {
	fn discover(
		&mut self,
		symbol: Symbol,
		children: &[State],
		states: SmallStateSet,
	) -> Result<(), Error> {
		let target = if let Some(&known) = self.index.get(states.as_slice()) {
			known
		} else {
			let state = self.result.add_state()?;
			if intersects(&states, self.final_) {
				self.result.final_.push_back(state);
			}
			self.index.insert(states.as_slice().to_vec(), state);
			self.sets.push(states);
			state
		};
		self.result
			.delta
			.add(Transition::new(symbol, children.to_vec(), target))?;
		Ok(())
	}
}

#[derive(Default)]
struct SubsetExpansion<'a> {
	enabled: Vec<Vec<&'a Transition>>,
	children: Vec<State>,
	cursor: Vec<usize>,
}

impl<'a> SubsetExpansion<'a> {
	fn expand(
		&mut self,
		symbol: Symbol,
		rules: &[&'a Transition],
		next: usize,
		construction: &mut Determinization<'_>,
	) -> Result<(), Error> {
		let arity = rules[0].children.len();
		self.enabled.resize_with(arity + 1, Vec::new);
		self.children.resize(arity, 0);
		self.cursor.resize(arity, 0);
		// The greatest child macrostate, at its first occurrence, anchors each tuple exactly once.
		for anchor in 0..arity {
			self.cursor.fill(0);
			self.cursor[anchor] = next;
			let mut position = 0;
			loop {
				if position == arity {
					let mut targets = SmallStateSet::new();
					for rule in &self.enabled[arity] {
						if targets.last() != Some(&rule.target) {
							targets.push_back(rule.target);
						}
					}
					construction.discover(symbol, &self.children, targets)?;
					position -= 1;
					continue;
				}
				let end = next + usize::from(position >= anchor);
				let child = self.cursor[position];
				if child == end {
					self.cursor[position] = if position == anchor { next } else { 0 };
					if position == 0 {
						break;
					}
					position -= 1;
					continue;
				}
				self.cursor[position] += 1;
				let (previous, matching) = self.enabled.split_at_mut(position + 1);
				let candidates = if position == 0 {
					rules
				} else {
					&previous[position]
				};
				let matching = &mut matching[0];
				matching.clear();
				let states = &construction.sets[child];
				matching.extend(
					candidates
						.iter()
						.copied()
						.filter(|rule| states.contains(rule.children[position])),
				);
				if !matching.is_empty() {
					self.children[position] = child as State;
					position += 1;
				}
			}
		}
		Ok(())
	}
}
