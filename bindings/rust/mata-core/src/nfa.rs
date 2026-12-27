//! [`Nfa`]: libmata's `mata::nfa::Nfa` without the alphabet and attributes.

use crate::{Delta, EPSILON, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost};

/// A nondeterministic finite automaton.
#[derive(Clone, Debug, Default)]
pub struct Nfa {
	/// The transitions.
	pub delta: Delta,
	/// The initial states.
	pub initial: SparseSet,
	/// The final states.
	pub final_: SparseSet,
}

impl Nfa {
	/// The automaton with no states.
	#[must_use]
	pub const fn new() -> Self {
		Nfa {
			delta: Delta::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		}
	}

	/// The automaton of `num_states` states with no transitions, no initial and no final states.
	#[must_use]
	pub fn with_states(num_states: usize) -> Self {
		Nfa {
			delta: Delta::with_states(num_states),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		}
	}

	/// The automaton of the single word `word`: the path `0 -word[0]-> 1 … -> word.len()`, 0 initial and
	/// `word.len()` final.
	#[doc(alias = "create_single_word_nfa")]
	#[must_use]
	pub fn from_word(word: &[Symbol]) -> Self {
		let mut posts: Vec<StatePost> = (1..=word.len() as State)
			.zip(word)
			.map(|(target, &symbol)| StatePost(vec![SymbolPost::single(symbol, target)]))
			.collect();
		posts.push(StatePost::new());
		let mut aut = Nfa {
			delta: Delta::from_posts(posts),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		};
		aut.initial.insert(0);
		aut.final_.insert(word.len() as State);
		aut
	}

	/// The number of states: one past the largest state of the transitions, the initial, or the final states.
	#[must_use]
	#[inline]
	pub fn num_states(&self) -> usize {
		self.initial
			.domain_size()
			.max(self.final_.domain_size())
			.max(self.delta.num_states())
	}

	/// Adds a state and returns it.
	pub fn add_state(&mut self) -> State {
		let state = self.num_states();
		self.delta.grow_to(state + 1);
		state as State
	}

	/// Adds the states up to `state` and returns `state`.
	///
	/// # Panics
	///
	/// If `state` is the reserved no-state sentinel.
	pub fn add_state_at(&mut self, state: State) -> State {
		assert_ne!(
			state,
			State::MAX,
			"the no-state sentinel cannot become a state"
		);
		self.delta.grow_to(state as usize + 1);
		state
	}

	/// Clears the transitions and all states while keeping storage for reuse.
	pub fn clear(&mut self) {
		self.delta.posts_mut().clear();
		self.initial.clear();
		self.initial.truncate();
		self.final_.clear();
		self.final_.truncate();
	}

	/// Adds the transition `source --symbol--> target`.
	pub fn add_transition(&mut self, source: State, symbol: Symbol, target: State) {
		self.delta.add(source, symbol, target);
	}

	/// Inserts a fresh path for `word` between two existing states. Returns `target`.
	///
	/// # Panics
	///
	/// If `word` is empty, an endpoint is out of range, or the new states exhaust the state space.
	pub fn insert_word(&mut self, source: State, word: &[Symbol], target: State) -> State {
		let next = self.num_states();
		assert!(
			(source.max(target) as usize) < next,
			"word endpoint is out of range"
		);
		self.insert_word_path(source, word, target, next)
	}

	/// Inserts a fresh path from `source` to a new state and returns that state.
	///
	/// # Panics
	///
	/// If `word` is empty, `source` is out of range, or the new states exhaust the state space.
	pub fn insert_word_to_new(&mut self, source: State, word: &[Symbol]) -> State {
		let target = self.num_states();
		assert!((source as usize) < target, "word source is out of range");
		assert!(target < State::MAX as usize, "state space exhausted");
		self.insert_word_path(source, word, target as State, target + 1)
	}

	fn insert_word_path(
		&mut self,
		source: State,
		word: &[Symbol],
		target: State,
		next: usize,
	) -> State {
		let (&last, rest) = word.split_last().expect("cannot insert an empty path");
		let end = next.checked_add(rest.len()).expect("state space exhausted");
		assert!(end <= State::MAX as usize, "state space exhausted");
		if let Some((&first, middle)) = rest.split_first() {
			self.delta.grow_to(end);
			self.delta.add(source, first, next as State);
			for ((q, q_next), &symbol) in (next..end - 1).zip(next + 1..end).zip(middle) {
				self.delta.posts_mut()[q].push(SymbolPost::single(symbol, q_next as State));
			}
			self.delta.posts_mut()[end - 1].push(SymbolPost::single(last, target));
		} else {
			self.delta.add(source, last, target);
		}
		target
	}

	/// Whether the initial states, final states, and transitions are identical, including state numbering.
	/// Unused states without posts do not affect the comparison.
	#[must_use]
	pub fn is_identical(&self, other: &Self) -> bool {
		fn same_set(lhs: &SparseSet, rhs: &SparseSet) -> bool {
			lhs.len() == rhs.len() && lhs.iter().all(|state| rhs.contains(state))
		}
		if !same_set(&self.initial, &other.initial) || !same_set(&self.final_, &other.final_) {
			return false;
		}
		let (lhs, rhs) = (self.delta.posts(), other.delta.posts());
		let common = lhs.len().min(rhs.len());
		lhs[..common] == rhs[..common]
			&& lhs[common..]
				.iter()
				.chain(&rhs[common..])
				.all(|post| post.is_empty())
	}

	/// The targets of `source --symbol-->`, without allocating or computing a closure.
	#[must_use]
	pub fn get_successors(&self, source: State, symbol: Symbol) -> &SmallStateSet {
		self.delta.get_successors(source, symbol)
	}

	/// Whether `symbol` is the default epsilon symbol.
	#[must_use]
	pub const fn is_epsilon(symbol: Symbol) -> bool {
		symbol == EPSILON
	}

	/// Whether the automaton has one initial state and at most one target per state and symbol.
	#[must_use]
	pub fn is_deterministic(&self) -> bool {
		self.initial.len() == 1
			&& self.delta.posts().iter().all(|post| {
				post.iter()
					.all(|symbol_post| symbol_post.targets.len() == 1)
			})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn from_word_builds_the_word_path() {
		let empty = Nfa::from_word(&[]);
		assert_eq!(empty.num_states(), 1);
		assert!(empty.initial.contains(0));
		assert!(empty.final_.contains(0));
		assert!(empty.delta.is_empty());

		let word = Nfa::from_word(&[7, EPSILON, 2]);
		assert_eq!(word.num_states(), 4);
		assert_eq!(word.initial.as_slice(), &[0]);
		assert_eq!(word.final_.as_slice(), &[3]);
		let transitions: Vec<_> = word.delta.transitions().collect();
		assert_eq!(transitions.len(), 3);
		for (index, transition) in transitions.iter().enumerate() {
			assert_eq!(transition.source, index as State);
			assert_eq!(transition.target, index as State + 1);
		}
		assert_eq!(transitions[0].symbol, 7);
		assert_eq!(transitions[1].symbol, EPSILON);
		assert_eq!(transitions[2].symbol, 2);
		assert_eq!(word.get_successors(0, 7).as_slice(), &[1]);
		assert!(word.get_successors(0, 8).is_empty());
		assert!(word.get_successors(99, 7).is_empty());
	}

	#[test]
	fn insert_word_links_existing_and_fresh_endpoints() {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		let target = aut.add_state_at(3);
		aut.final_.insert(target);
		assert_eq!(aut.insert_word(0, &[7, EPSILON, 8], target), target);
		assert!(aut.is_in_lang(&[7, 8], true));
		let next = aut.insert_word_to_new(target, &[9, 10]);
		aut.final_.insert(next);
		assert!(aut.is_in_lang(&[7, 8, 9, 10], true));
		assert!(!aut.is_in_lang(&[7, 8, 10], true));
		assert_eq!(aut.get_word_for_path(&[3, 7, 6]), Some(vec![9, 10]));
	}

	#[test]
	fn identity_ignores_set_order_and_unused_states_but_not_targets() {
		let mut aut = Nfa::from_word(&[1]);
		aut.initial.insert(1);
		let mut other = Nfa::with_states(8);
		other.initial.insert(1);
		other.initial.insert(0);
		other.final_.insert(1);
		other.add_transition(0, 1, 1);
		assert!(aut.is_identical(&other));
		other.add_transition(0, 1, 0);
		assert!(!aut.is_identical(&other));
		other.clear();
		assert_eq!(other.num_states(), 0);
		assert!(other.is_identical(&Nfa::new()));
		assert!(Nfa::is_epsilon(EPSILON));
		assert!(!Nfa::is_epsilon(EPSILON - 1));
	}
}
