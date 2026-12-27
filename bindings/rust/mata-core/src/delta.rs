//! The transition relation: [`Delta`], [`StatePost`], [`SymbolPost`] (libmata's `mata::Delta` of an NFA).

use std::ops::{Deref, DerefMut};

use crate::{SmallStateSet, State, Symbol};

/// The targets of the transitions from one state under one symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolPost {
	/// The symbol.
	pub symbol: Symbol,
	/// The target states.
	pub targets: SmallStateSet,
}

impl SymbolPost {
	/// The post of `symbol` with no targets.
	#[must_use]
	#[inline]
	pub const fn new(symbol: Symbol) -> Self {
		SymbolPost {
			symbol,
			targets: SmallStateSet::new(),
		}
	}

	/// The post of `symbol` with the single target `target`.
	#[must_use]
	#[inline]
	pub const fn single(symbol: Symbol, target: State) -> Self {
		SymbolPost {
			symbol,
			targets: SmallStateSet::single(target),
		}
	}
}

/// The transitions from one state: [`SymbolPost`]s with distinct symbols, sorted by symbol.
///
/// Dereferences to the vector of posts; code that pushes into it keeps them sorted, as with libmata's
/// `StatePost::push_back`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatePost(pub Vec<SymbolPost>);

impl StatePost {
	/// The empty post.
	#[must_use]
	pub const fn new() -> Self {
		StatePost(Vec::new())
	}

	/// The index of the post of `symbol`.
	///
	/// # Errors
	///
	/// Where to insert the post of `symbol`, if there is none.
	#[inline]
	pub fn search(&self, symbol: Symbol) -> Result<usize, usize> {
		self.0.binary_search_by(|post| post.symbol.cmp(&symbol))
	}

	/// The post of `symbol`, if there is one.
	#[must_use]
	#[inline]
	pub fn find(&self, symbol: Symbol) -> Option<&SymbolPost> {
		self.search(symbol).ok().map(|index| &self.0[index])
	}

	/// The post of `symbol`, inserted empty if there is none.
	#[inline]
	pub fn find_or_insert(&mut self, symbol: Symbol) -> &mut SymbolPost {
		let index = match self.0.last() {
			Some(last) if last.symbol < symbol => {
				self.0.push(SymbolPost::new(symbol));
				self.0.len() - 1
			}
			None => {
				self.0.push(SymbolPost::new(symbol));
				0
			}
			_ => match self.search(symbol) {
				Ok(index) => index,
				Err(index) => {
					self.0.insert(index, SymbolPost::new(symbol));
					index
				}
			},
		};
		&mut self.0[index]
	}

	/// The number of transitions.
	#[must_use]
	pub fn num_transitions(&self) -> usize {
		self.0.iter().map(|post| post.targets.len()).sum()
	}
}

impl Deref for StatePost {
	type Target = Vec<SymbolPost>;

	#[inline]
	fn deref(&self) -> &Vec<SymbolPost> {
		&self.0
	}
}

impl DerefMut for StatePost {
	#[inline]
	fn deref_mut(&mut self) -> &mut Vec<SymbolPost> {
		&mut self.0
	}
}

/// The empty post that [`Delta::state_post`] returns for states without one.
static EMPTY_POST: StatePost = StatePost::new();
static EMPTY_TARGETS: SmallStateSet = SmallStateSet::new();

/// A transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Transition {
	/// The source state.
	pub source: State,
	/// The symbol.
	pub symbol: Symbol,
	/// The target state.
	pub target: State,
}

/// The transition relation: one [`StatePost`] per state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Delta {
	posts: Vec<StatePost>,
}

impl Delta {
	/// The relation with no states.
	#[must_use]
	pub const fn new() -> Self {
		Delta { posts: Vec::new() }
	}

	/// The relation of `num_states` states without transitions.
	#[must_use]
	pub fn with_states(num_states: usize) -> Self {
		Delta {
			posts: vec![StatePost::new(); num_states],
		}
	}

	/// The relation of the given posts.
	#[must_use]
	pub fn from_posts(posts: Vec<StatePost>) -> Self {
		Delta { posts }
	}

	/// The number of states with a post (the states with no transitions included).
	#[must_use]
	#[inline]
	pub fn num_states(&self) -> usize {
		self.posts.len()
	}

	/// The posts, by source state.
	#[must_use]
	#[inline]
	pub fn posts(&self) -> &[StatePost] {
		&self.posts
	}

	/// The posts, by source state, to edit.
	#[inline]
	pub fn posts_mut(&mut self) -> &mut Vec<StatePost> {
		&mut self.posts
	}

	/// The post of `state`; empty if it has none.
	#[must_use]
	#[inline]
	pub fn state_post(&self, state: State) -> &StatePost {
		self.posts.get(state as usize).unwrap_or(&EMPTY_POST)
	}

	/// The targets under `symbol`, empty when the state or symbol has no post.
	#[must_use]
	#[inline]
	pub fn get_successors(&self, state: State, symbol: Symbol) -> &SmallStateSet {
		self.state_post(state)
			.find(symbol)
			.map_or(&EMPTY_TARGETS, |post| &post.targets)
	}

	/// The post of `state` to edit, adding the posts up to it.
	#[inline]
	pub fn mutable_state_post(&mut self, state: State) -> &mut StatePost {
		self.grow_to(state as usize + 1);
		&mut self.posts[state as usize]
	}

	/// Adds the posts up to `num_states`.
	pub fn grow_to(&mut self, num_states: usize) {
		match num_states.saturating_sub(self.posts.len()) {
			0 => {}
			1 => self.posts.push(StatePost::new()),
			_ => self.posts.resize_with(num_states, StatePost::new),
		}
	}

	pub(crate) fn append_shifted_move(&mut self, mut other: Self, offset: State) {
		debug_assert!(self.posts.len() <= offset as usize);
		let additional = offset as usize - self.posts.len() + other.posts.len();
		self.posts.reserve(additional);
		self.grow_to(offset as usize);
		if offset != 0 {
			for post in &mut other.posts {
				for symbols in &mut post.0 {
					symbols.targets.shift(offset);
				}
			}
		}
		self.posts.append(&mut other.posts);
	}

	/// Adds the transition `source --symbol--> target`.
	pub fn add(&mut self, source: State, symbol: Symbol, target: State) {
		self.grow_to(source.max(target) as usize + 1);
		self.posts[source as usize]
			.find_or_insert(symbol)
			.targets
			.insert(target);
	}

	/// Whether the transition `source --symbol--> target` is present.
	#[must_use]
	pub fn contains(&self, source: State, symbol: Symbol, target: State) -> bool {
		self.state_post(source)
			.find(symbol)
			.is_some_and(|post| post.targets.contains(target))
	}

	/// The number of transitions.
	#[must_use]
	pub fn num_transitions(&self) -> usize {
		self.posts.iter().map(StatePost::num_transitions).sum()
	}

	/// Whether there are no transitions (posts with no targets count none, as in libmata).
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.posts.iter().all(|post| {
			post.iter()
				.all(|symbol_post| symbol_post.targets.is_empty())
		})
	}

	/// All transitions, ordered by source, symbol, and target.
	pub fn transitions(&self) -> impl Iterator<Item = Transition> + '_ {
		self.posts.iter().enumerate().flat_map(|(source, post)| {
			post.iter().flat_map(move |symbol_post| {
				symbol_post.targets.iter().map(move |&target| Transition {
					source: source as State,
					symbol: symbol_post.symbol,
					target,
				})
			})
		})
	}
}
