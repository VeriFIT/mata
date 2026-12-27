//! Ranked bottom-up tree automata and structure-preserving tree transducers.

use std::collections::BTreeMap;
use std::fmt;

use crate::{SmallStateSet, State, Symbol};

/// The `.mata` section type of an explicit tree automaton.
pub const TYPE_TA: &str = "TA-explicit";
/// The `.mata` section type of an explicit tree transducer.
pub const TYPE_TT: &str = "TT-explicit";

/// An error in ranked storage, an operation, or an explicit tree input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
	/// The number of states exceeds the largest usable state number.
	StateOverflow,
	/// Adding a symbol with a different rank than its existing rank.
	Rank {
		/// The symbol with inconsistent ranks.
		symbol: Symbol,
		/// The rank already recorded.
		expected: usize,
		/// The attempted new rank.
		actual: usize,
	},
	/// A transducer rule disagrees with either ranked alphabet.
	TransducerRank,
	/// A low-level automaton violates its state bounds or rule index.
	Invalid(&'static str),
	/// An operation was requested with unsupported parameters.
	Unsupported(&'static str),
	/// A malformed input section, symbol name, or failed read.
	Parse(String),
}

impl fmt::Display for Error {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::StateOverflow => write!(
				out,
				"mata: state numbers have to stay below Limits::max_state ({}); rebuild Mata with MATA_STATE_BITS=64 for more states",
				State::MAX
			),
			Self::Rank {
				symbol,
				expected,
				actual,
			} => write!(
				out,
				"ranked alphabet: symbol {symbol} has arity {expected}, not {actual}"
			),
			Self::TransducerRank => {
				out.write_str("tree transducer rule rank disagrees with its ranked alphabet")
			}
			Self::Invalid(message) | Self::Unsupported(message) => out.write_str(message),
			Self::Parse(message) => out.write_str(message),
		}
	}
}

impl std::error::Error for Error {}

pub(crate) fn state_from_index(index: usize) -> Result<State, Error> {
	if index < State::MAX as usize {
		Ok(index as State)
	} else {
		Err(Error::StateOverflow)
	}
}

fn state_bound(state: State) -> Result<usize, Error> {
	if state == State::MAX {
		Err(Error::StateOverflow)
	} else {
		Ok(state as usize + 1)
	}
}

fn check_state_count(count: usize) -> Result<(), Error> {
	if count > State::MAX as usize {
		Err(Error::StateOverflow)
	} else {
		Ok(())
	}
}

/// A symbol table that assigns one arity to each ranked symbol.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RankedAlphabet(BTreeMap<Symbol, usize>);

impl RankedAlphabet {
	/// An empty ranked alphabet.
	#[must_use]
	pub const fn new() -> Self {
		Self(BTreeMap::new())
	}

	/// Constructs the table from symbol/arity pairs.
	///
	/// # Errors
	///
	/// If a symbol appears at two different ranks.
	pub fn from_pairs(pairs: impl IntoIterator<Item = (Symbol, usize)>) -> Result<Self, Error> {
		let mut result = Self::new();
		for (symbol, arity) in pairs {
			result.add(symbol, arity)?;
		}
		Ok(result)
	}

	/// Records the arity, returning whether it was newly inserted.
	///
	/// # Errors
	///
	/// If the symbol already has a different arity.
	pub fn add(&mut self, symbol: Symbol, arity: usize) -> Result<bool, Error> {
		use std::collections::btree_map::Entry;
		match self.0.entry(symbol) {
			Entry::Vacant(entry) => {
				entry.insert(arity);
				Ok(true)
			}
			Entry::Occupied(entry) if *entry.get() == arity => Ok(false),
			Entry::Occupied(entry) => Err(Error::Rank {
				symbol,
				expected: *entry.get(),
				actual: arity,
			}),
		}
	}

	/// The rank of a known symbol.
	#[must_use]
	pub fn arity(&self, symbol: Symbol) -> Option<usize> {
		self.0.get(&symbol).copied()
	}

	/// Whether the symbol is absent or has the given arity.
	#[must_use]
	pub fn is_compatible(&self, symbol: Symbol, arity: usize) -> bool {
		self.arity(symbol).is_none_or(|known| known == arity)
	}

	/// The arities indexed by symbol.
	#[must_use]
	pub const fn arities(&self) -> &BTreeMap<Symbol, usize> {
		&self.0
	}

	/// The number of symbols in the table.
	#[must_use]
	pub fn len(&self) -> usize {
		self.0.len()
	}

	/// Whether the table contains no symbols.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}
}

/// A ground tree whose children are ordered and may repeat.
#[derive(Debug)]
pub struct Tree {
	/// The root symbol.
	pub symbol: Symbol,
	/// The ordered subtrees.
	pub children: Vec<Self>,
}

impl Tree {
	/// Constructs a tree with the given symbol and children.
	#[must_use]
	pub const fn new(symbol: Symbol, children: Vec<Self>) -> Self {
		Self { symbol, children }
	}

	/// Constructs a leaf with a nullary symbol.
	#[must_use]
	pub const fn leaf(symbol: Symbol) -> Self {
		Self::new(symbol, Vec::new())
	}
}

impl Clone for Tree {
	fn clone(&self) -> Self {
		build_tree(
			self,
			|tree| (tree.symbol, tree.children.as_slice()),
			|tree| tree,
		)
	}
}

impl PartialEq for Tree {
	fn eq(&self, other: &Self) -> bool {
		let mut current = (self, other);
		let mut pending = Vec::new();
		loop {
			let (left, right) = current;
			if left.symbol != right.symbol || left.children.len() != right.children.len() {
				return false;
			}
			if let (Some((first_left, rest_left)), Some((first_right, rest_right))) =
				(left.children.split_first(), right.children.split_first())
			{
				pending.extend(rest_left.iter().zip(rest_right).rev());
				current = (first_left, first_right);
			} else if let Some(next) = pending.pop() {
				current = next;
			} else {
				return true;
			}
		}
	}
}

impl Eq for Tree {}

impl Drop for Tree {
	fn drop(&mut self) {
		let mut pending = std::mem::take(&mut self.children);
		while let Some(mut child) = pending.pop() {
			if pending.is_empty() {
				pending = std::mem::take(&mut child.children);
			} else {
				pending.append(&mut child.children);
			}
		}
	}
}

/// Unfold a witness by visiting only its generators, without recursing on its depth.
pub(crate) fn build_tree<'a, Node: Copy, Child: 'a>(
	root: Node,
	parts: impl Fn(Node) -> (Symbol, &'a [Child]),
	child_node: impl Fn(&'a Child) -> Node,
) -> Tree {
	let (symbol, children) = parts(root);
	let mut tree = Tree::new(symbol, Vec::with_capacity(children.len()));
	let mut children = children.iter();
	let mut pending = Vec::new();
	loop {
		if let Some(child) = children.next() {
			let (symbol, next) = parts(child_node(child));
			if next.is_empty() {
				tree.children.push(Tree::leaf(symbol));
			} else {
				pending.push((tree, children));
				tree = Tree::new(symbol, Vec::with_capacity(next.len()));
				children = next.iter();
			}
		} else if let Some((mut parent, rest)) = pending.pop() {
			parent.children.push(tree);
			tree = parent;
			children = rest;
		} else {
			return tree;
		}
	}
}

/// A ranked rule `symbol(children) -> target`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Transition {
	/// The recognized symbol at the root of the rule.
	pub symbol: Symbol,
	/// The ordered states of its children.
	pub children: Vec<State>,
	/// The resulting state.
	pub target: State,
}

impl Transition {
	/// Constructs a rule, without inserting it into a ranked alphabet.
	#[must_use]
	pub const fn new(symbol: Symbol, children: Vec<State>, target: State) -> Self {
		Self {
			symbol,
			children,
			target,
		}
	}

	/// Constructs a nullary rule.
	#[must_use]
	pub const fn nullary(symbol: Symbol, target: State) -> Self {
		Self::new(symbol, Vec::new(), target)
	}
}

/// Target-indexed ranked rules, with duplicates suppressed.
#[derive(Clone, Debug, Default)]
pub struct Delta {
	alphabet: RankedAlphabet,
	transitions: BTreeMap<State, Vec<Transition>>,
	len: usize,
}

impl Delta {
	/// An empty rule store with the given alphabet.
	#[must_use]
	pub const fn new(alphabet: RankedAlphabet) -> Self {
		Self {
			alphabet,
			transitions: BTreeMap::new(),
			len: 0,
		}
	}

	/// Adds a rule, returning whether it was not present yet.
	///
	/// # Errors
	///
	/// If the rule uses the state sentinel or conflicts with the symbol rank.
	pub fn add(&mut self, rule: Transition) -> Result<bool, Error> {
		state_bound(rule.target)?;
		for &state in &rule.children {
			state_bound(state)?;
		}
		self.alphabet.add(rule.symbol, rule.children.len())?;
		Ok(insert_rule(
			&mut self.transitions,
			&mut self.len,
			rule.target,
			rule,
		))
	}

	/// Whether the exact rule is stored.
	#[must_use]
	pub fn contains(&self, rule: &Transition) -> bool {
		self[rule.target].contains(rule)
	}

	/// The number of rules.
	#[must_use]
	pub const fn len(&self) -> usize {
		self.len
	}

	/// Whether there are no rules.
	#[must_use]
	pub const fn is_empty(&self) -> bool {
		self.len == 0
	}

	/// Removes all rules and symbol ranks.
	pub fn clear(&mut self) {
		*self = Self::default();
	}

	/// The ranked alphabet, including declared symbols without rules.
	#[must_use]
	pub const fn alphabet(&self) -> &RankedAlphabet {
		&self.alphabet
	}

	/// The rules grouped by target state.
	#[must_use]
	pub const fn transitions(&self) -> &BTreeMap<State, Vec<Transition>> {
		&self.transitions
	}

	/// The number of states with at least one rule targeting them.
	#[must_use]
	pub fn num_of_targets(&self) -> usize {
		self.transitions.len()
	}

	/// The rules in target order, and in insertion order within each target.
	pub fn iter(&self) -> impl Iterator<Item = &Transition> {
		self.transitions.values().flatten()
	}
}

impl std::ops::Index<State> for Delta {
	type Output = [Transition];

	fn index(&self, target: State) -> &Self::Output {
		self.transitions.get(&target).map_or(&[], Vec::as_slice)
	}
}

fn insert_rule<T: PartialEq>(
	map: &mut BTreeMap<State, Vec<T>>,
	len: &mut usize,
	target: State,
	rule: T,
) -> bool {
	let rules = map.entry(target).or_default();
	if rules.contains(&rule) {
		return false;
	}
	rules.push(rule);
	*len += 1;
	true
}

/// A nondeterministic ranked bottom-up tree automaton with no initial states.
#[derive(Clone, Debug, Default)]
pub struct Ta {
	/// States that accept at the root.
	pub final_: SmallStateSet,
	/// The ranked rules.
	pub delta: Delta,
	num_states: usize,
}

impl Ta {
	/// An empty automaton using the given ranked alphabet.
	#[must_use]
	pub const fn new(alphabet: RankedAlphabet) -> Self {
		Self {
			final_: SmallStateSet::new(),
			delta: Delta::new(alphabet),
			num_states: 0,
		}
	}

	/// An automaton with numbered states, no rules or final states, and a predefined alphabet.
	///
	/// # Errors
	///
	/// If the state count is outside the state range.
	pub fn with_states(num_states: usize, alphabet: RankedAlphabet) -> Result<Self, Error> {
		check_state_count(num_states)?;
		Ok(Self {
			num_states,
			..Self::new(alphabet)
		})
	}

	/// Constructs an automaton, growing its state count to fit its rules and final states.
	///
	/// # Errors
	///
	/// If the state count overflows or a final state is the state sentinel.
	pub fn from_delta(
		delta: Delta,
		final_: SmallStateSet,
		num_states: usize,
	) -> Result<Self, Error> {
		let num_states = state_count(
			num_states,
			&final_,
			delta
				.iter()
				.map(|rule| (rule.target, rule.children.as_slice())),
		)?;
		Ok(Self {
			final_,
			delta,
			num_states,
		})
	}

	/// The number of states (allowed IDs are `0..num_of_states()`).
	#[must_use]
	pub const fn num_of_states(&self) -> usize {
		self.num_states
	}

	/// Appends a fresh state.
	///
	/// # Errors
	///
	/// If no state ID remains below the sentinel.
	pub fn add_state(&mut self) -> Result<State, Error> {
		let state = state_from_index(self.num_states)?;
		self.num_states += 1;
		Ok(state)
	}

	/// Makes `state` available without changing previously allocated IDs.
	///
	/// # Errors
	///
	/// If `state` is the state sentinel.
	pub fn add_state_with_id(&mut self, state: State) -> Result<State, Error> {
		self.num_states = self.num_states.max(state_bound(state)?);
		Ok(state)
	}

	/// Registers the rule and any new states in it.
	///
	/// # Errors
	///
	/// If the rule uses the state sentinel or conflicts with the symbol rank.
	pub fn add_transition(&mut self, rule: Transition) -> Result<bool, Error> {
		self.add_state_with_id(rule.target)?;
		for &child in &rule.children {
			self.add_state_with_id(child)?;
		}
		self.delta.add(rule)
	}

	/// Checks state bounds and the consistency of the target index and ranked alphabet.
	///
	/// # Errors
	///
	/// When directly assigned rules or final states violate the state bounds.
	pub fn validate(&self) -> Result<(), Error> {
		if self
			.final_
			.last()
			.is_some_and(|&state| state as usize >= self.num_states)
		{
			return Err(Error::Invalid("TA final state is outside the state set"));
		}
		for (&target, rules) in self.delta.transitions() {
			if target as usize >= self.num_states {
				return Err(Error::Invalid(
					"TA transition target is outside the state set",
				));
			}
			for rule in rules {
				if rule.target != target
					|| self.delta.alphabet().arity(rule.symbol) != Some(rule.children.len())
				{
					return Err(Error::Invalid(
						"TA target index or ranked alphabet is inconsistent",
					));
				}
				if rule
					.children
					.iter()
					.any(|&child| child as usize >= self.num_states)
				{
					return Err(Error::Invalid(
						"TA transition child is outside the state set",
					));
				}
			}
		}
		Ok(())
	}
}

fn state_count<'a>(
	mut count: usize,
	final_: &SmallStateSet,
	rules: impl Iterator<Item = (State, &'a [State])>,
) -> Result<usize, Error> {
	check_state_count(count)?;
	for (target, children) in rules {
		count = count.max(state_bound(target)?);
		for &child in children {
			count = count.max(state_bound(child)?);
		}
	}
	if let Some(&state) = final_.last() {
		count = count.max(state_bound(state)?);
	}
	Ok(count)
}

/// A structure-preserving rule `input(children) -> output : target`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TransducerTransition {
	/// The input symbol.
	pub input_symbol: Symbol,
	/// The ordered states of the children on both tracks.
	pub children: Vec<State>,
	/// The output symbol.
	pub output_symbol: Symbol,
	/// The resulting state.
	pub target: State,
}

impl TransducerTransition {
	/// Constructs a rule, without registering its two ranks.
	#[must_use]
	pub const fn new(
		input_symbol: Symbol,
		children: Vec<State>,
		output_symbol: Symbol,
		target: State,
	) -> Self {
		Self {
			input_symbol,
			children,
			output_symbol,
			target,
		}
	}

	/// Constructs a nullary transducer rule.
	#[must_use]
	pub const fn nullary(input_symbol: Symbol, output_symbol: Symbol, target: State) -> Self {
		Self::new(input_symbol, Vec::new(), output_symbol, target)
	}
}

/// Target-indexed transducer rules, with independent input and output ranked alphabets.
#[derive(Clone, Debug, Default)]
pub struct TransducerDelta {
	input: RankedAlphabet,
	output: RankedAlphabet,
	transitions: BTreeMap<State, Vec<TransducerTransition>>,
	len: usize,
}

impl TransducerDelta {
	/// An empty rule store with the given ranked alphabets.
	#[must_use]
	pub const fn new(input: RankedAlphabet, output: RankedAlphabet) -> Self {
		Self {
			input,
			output,
			transitions: BTreeMap::new(),
			len: 0,
		}
	}

	/// Adds a rule, returning whether it was not present yet.
	///
	/// # Errors
	///
	/// If the rule uses the state sentinel or either rank disagrees with its alphabet.
	pub fn add(&mut self, rule: TransducerTransition) -> Result<bool, Error> {
		state_bound(rule.target)?;
		for &child in &rule.children {
			state_bound(child)?;
		}
		let arity = rule.children.len();
		if !self.input.is_compatible(rule.input_symbol, arity)
			|| !self.output.is_compatible(rule.output_symbol, arity)
		{
			return Err(Error::TransducerRank);
		}
		self.input.add(rule.input_symbol, arity)?;
		self.output.add(rule.output_symbol, arity)?;
		Ok(insert_rule(
			&mut self.transitions,
			&mut self.len,
			rule.target,
			rule,
		))
	}

	/// Whether the exact rule is stored.
	#[must_use]
	pub fn contains(&self, rule: &TransducerTransition) -> bool {
		self[rule.target].contains(rule)
	}

	/// The number of rules.
	#[must_use]
	pub const fn len(&self) -> usize {
		self.len
	}

	/// Whether there are no rules.
	#[must_use]
	pub const fn is_empty(&self) -> bool {
		self.len == 0
	}

	/// Removes all rules and both ranked alphabets.
	pub fn clear(&mut self) {
		*self = Self::default();
	}

	/// The input ranked alphabet.
	#[must_use]
	pub const fn input_alphabet(&self) -> &RankedAlphabet {
		&self.input
	}

	/// The output ranked alphabet.
	#[must_use]
	pub const fn output_alphabet(&self) -> &RankedAlphabet {
		&self.output
	}

	/// The rules grouped by target state.
	#[must_use]
	pub const fn transitions(&self) -> &BTreeMap<State, Vec<TransducerTransition>> {
		&self.transitions
	}

	/// The rules in target order, and in insertion order within each target.
	pub fn iter(&self) -> impl Iterator<Item = &TransducerTransition> {
		self.transitions.values().flatten()
	}
}

impl std::ops::Index<State> for TransducerDelta {
	type Output = [TransducerTransition];

	fn index(&self, target: State) -> &Self::Output {
		self.transitions.get(&target).map_or(&[], Vec::as_slice)
	}
}

/// A nondeterministic structure-preserving ranked bottom-up tree transducer.
#[derive(Clone, Debug, Default)]
pub struct TreeTransducer {
	/// States that accept at the root.
	pub final_: SmallStateSet,
	/// The ranked transducer rules.
	pub delta: TransducerDelta,
	num_states: usize,
}

impl TreeTransducer {
	/// An empty transducer with the two given ranked alphabets.
	#[must_use]
	pub const fn new(input: RankedAlphabet, output: RankedAlphabet) -> Self {
		Self {
			final_: SmallStateSet::new(),
			delta: TransducerDelta::new(input, output),
			num_states: 0,
		}
	}

	/// A transducer with numbered states and no rules or final states.
	///
	/// # Errors
	///
	/// If the state count is outside the state range.
	pub fn with_states(
		num_states: usize,
		input: RankedAlphabet,
		output: RankedAlphabet,
	) -> Result<Self, Error> {
		check_state_count(num_states)?;
		Ok(Self {
			num_states,
			..Self::new(input, output)
		})
	}

	/// Constructs a transducer, growing its state count to fit its rules and final states.
	///
	/// # Errors
	///
	/// If the state count overflows or a final state is the state sentinel.
	pub fn from_delta(
		delta: TransducerDelta,
		final_: SmallStateSet,
		num_states: usize,
	) -> Result<Self, Error> {
		let num_states = state_count(
			num_states,
			&final_,
			delta
				.iter()
				.map(|rule| (rule.target, rule.children.as_slice())),
		)?;
		Ok(Self {
			final_,
			delta,
			num_states,
		})
	}

	/// The number of states.
	#[must_use]
	pub const fn num_of_states(&self) -> usize {
		self.num_states
	}

	/// Appends a fresh state.
	///
	/// # Errors
	///
	/// If no state ID remains below the sentinel.
	pub fn add_state(&mut self) -> Result<State, Error> {
		let state = state_from_index(self.num_states)?;
		self.num_states += 1;
		Ok(state)
	}

	/// Makes `state` available without changing previously allocated IDs.
	///
	/// # Errors
	///
	/// If `state` is the state sentinel.
	pub fn add_state_with_id(&mut self, state: State) -> Result<State, Error> {
		self.num_states = self.num_states.max(state_bound(state)?);
		Ok(state)
	}

	/// Registers the rule and any new states in it.
	///
	/// # Errors
	///
	/// If the rule uses the state sentinel or either rank disagrees with its alphabet.
	pub fn add_transition(&mut self, rule: TransducerTransition) -> Result<bool, Error> {
		self.add_state_with_id(rule.target)?;
		for &child in &rule.children {
			self.add_state_with_id(child)?;
		}
		self.delta.add(rule)
	}

	/// Checks state bounds and the consistency of the index and ranks on both tracks.
	///
	/// # Errors
	///
	/// When directly assigned rules or final states violate the state bounds.
	pub fn validate(&self) -> Result<(), Error> {
		if self
			.final_
			.last()
			.is_some_and(|&state| state as usize >= self.num_states)
		{
			return Err(Error::Invalid(
				"tree transducer final state is outside the state set",
			));
		}
		for (&target, rules) in self.delta.transitions() {
			if target as usize >= self.num_states {
				return Err(Error::Invalid(
					"tree transducer target is outside the state set",
				));
			}
			for rule in rules {
				let arity = Some(rule.children.len());
				if rule.target != target
					|| self.delta.input.arity(rule.input_symbol) != arity
					|| self.delta.output.arity(rule.output_symbol) != arity
				{
					return Err(Error::Invalid(
						"tree transducer target index or ranked alphabet is inconsistent",
					));
				}
				if rule
					.children
					.iter()
					.any(|&state| state as usize >= self.num_states)
				{
					return Err(Error::Invalid(
						"tree transducer child is outside the state set",
					));
				}
			}
		}
		Ok(())
	}
}
