//! Automata with transitions labelled by closed symbol intervals.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Deref, Index};

use crate::{EPSILON, Nfa, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost, Word};

/// The NFT wildcard label. In an interval NFA this is an ordinary symbol, but its explicit
/// singleton is not merged into the preceding interval.
pub const DONT_CARE: Symbol = EPSILON - 1;

/// An inclusive interval of symbols. Transition intervals never mix epsilon and ordinary symbols.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Interval {
	/// First symbol of the interval.
	pub lo: Symbol,
	/// Last symbol of the interval, inclusive.
	pub hi: Symbol,
}

impl Interval {
	/// Creates the inclusive interval `[lo, hi]`.
	#[must_use]
	pub const fn new(lo: Symbol, hi: Symbol) -> Self {
		Self { lo, hi }
	}

	/// Creates the interval containing only `symbol`.
	#[must_use]
	pub const fn singleton(symbol: Symbol) -> Self {
		Self::new(symbol, symbol)
	}

	/// Whether `symbol` belongs to the interval.
	#[must_use]
	pub const fn contains(self, symbol: Symbol) -> bool {
		self.lo <= symbol && symbol <= self.hi
	}

	/// The number of symbols, including both endpoints.
	#[must_use]
	pub const fn size(self) -> u64 {
		self.hi as u64 + 1 - self.lo as u64
	}

	/// Whether this is exactly the epsilon singleton.
	#[must_use]
	pub const fn is_epsilon(self) -> bool {
		self.lo == EPSILON
	}

	/// Whether the bounds are ordered and do not join epsilon to ordinary symbols.
	#[must_use]
	pub const fn is_valid(self) -> bool {
		self.lo <= self.hi && (self.hi != EPSILON || self.is_epsilon())
	}

	/// The overlap with `other`, or `None` when the intervals are disjoint.
	#[must_use]
	pub fn intersection(self, other: Self) -> Option<Self> {
		let lo = self.lo.max(other.lo);
		let hi = self.hi.min(other.hi);
		(lo <= hi).then_some(Self::new(lo, hi))
	}
}

impl From<Symbol> for Interval {
	fn from(symbol: Symbol) -> Self {
		Self::singleton(symbol)
	}
}

impl fmt::Display for Interval {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		if self.lo == self.hi {
			write!(out, "{}", self.lo)
		} else {
			write!(out, "[{}-{}]", self.lo, self.hi)
		}
	}
}

fn touches(hi: Symbol, lo: Symbol) -> bool {
	u64::from(hi) + 1 == u64::from(lo) && lo != EPSILON && lo != DONT_CARE
}

/// The nonempty target set shared by every symbol of an interval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntervalPostEntry {
	/// Symbols sharing the target set.
	pub interval: Interval,
	/// Targets reached by every symbol of `interval`.
	pub targets: SmallStateSet,
}

/// A state post: disjoint, sorted intervals, maximal except at special singleton boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IntervalPost(Vec<IntervalPostEntry>);

impl IntervalPost {
	/// Creates an empty post.
	#[must_use]
	pub const fn new() -> Self {
		Self(Vec::new())
	}

	/// The sorted, disjoint entries of the post.
	#[must_use]
	pub fn entries(&self) -> &[IntervalPostEntry] {
		&self.0
	}

	/// Reserves space for `additional` entries.
	pub fn reserve(&mut self, additional: usize) {
		self.0.reserve(additional);
	}

	/// Removes every entry.
	pub fn clear(&mut self) {
		self.0.clear();
	}

	/// The targets of `symbol`, if present.
	#[must_use]
	pub fn find(&self, symbol: Symbol) -> Option<&SmallStateSet> {
		self.0
			.get(self.0.partition_point(|entry| entry.interval.hi < symbol))
			.filter(|entry| entry.interval.lo <= symbol)
			.map(|entry| &entry.targets)
	}

	/// Appends a valid interval above all existing entries; merges a touching entry with equal targets.
	///
	/// # Panics
	///
	/// If the interval overlaps or is out of order, is not valid, or has no targets.
	pub fn append(&mut self, interval: Interval, targets: SmallStateSet) {
		assert!(interval.is_valid() && !targets.is_empty());
		Self::push(&mut self.0, interval, targets);
	}

	/// The post of `(interval, target)` pairs sorted by interval, then target, or `None` when two distinct
	/// intervals overlap.
	pub(crate) fn from_sorted(
		items: impl ExactSizeIterator<Item = (Interval, State)>,
	) -> Option<Self> {
		let mut post = Self::new();
		post.reserve(items.len());
		let mut current: Option<(Interval, SmallStateSet)> = None;
		for (interval, target) in items {
			if let Some((at, targets)) = &mut current {
				if *at == interval {
					if targets.last() != Some(&target) {
						targets.push_back(target);
					}
					continue;
				}
				if at.hi >= interval.lo {
					return None;
				}
			}
			if let Some((at, targets)) = current.replace((interval, SmallStateSet::single(target)))
			{
				post.append(at, targets);
			}
		}
		if let Some((at, targets)) = current {
			post.append(at, targets);
		}
		Some(post)
	}

	/// The post of the explicit `post` with every symbol replaced by its `interval`, merging touching intervals
	/// with equal targets.
	///
	/// # Panics
	///
	/// If an interval is not valid or does not lie above the previous one.
	fn from_explicit(post: &StatePost, interval: impl Fn(Symbol) -> Interval) -> Self {
		// Most posts have a single entry, for which a growing vector would allocate four.
		let mut entries: Vec<IntervalPostEntry> = Vec::with_capacity(post.len().min(4));
		for SymbolPost { symbol, targets } in post.iter().filter(|post| !post.targets.is_empty()) {
			let interval = interval(*symbol);
			assert!(interval.is_valid());
			if let Some(last) = entries.last_mut() {
				assert!(
					last.interval.hi < interval.lo,
					"overlapping interval append"
				);
				if touches(last.interval.hi, interval.lo) && last.targets == *targets {
					last.interval.hi = interval.hi;
					continue;
				}
			}
			entries.push(IntervalPostEntry {
				interval,
				targets: targets.clone(),
			});
		}
		Self(entries)
	}

	/// Keeps the targets `staying` marks, renamed by the ascending `renaming`, and merges the intervals this makes equal.
	fn defragment(&mut self, staying: &[bool], renaming: &[State]) {
		self.0.retain_mut(|entry| {
			entry.targets.defragment(staying, renaming);
			!entry.targets.is_empty()
		});
		self.0.dedup_by(|entry, last| {
			let merges =
				touches(last.interval.hi, entry.interval.lo) && last.targets == entry.targets;
			if merges {
				last.interval.hi = entry.interval.hi;
			}
			merges
		});
	}

	fn push(entries: &mut Vec<IntervalPostEntry>, interval: Interval, targets: SmallStateSet) {
		if let Some(last) = entries.last_mut() {
			assert!(
				last.interval.hi < interval.lo,
				"overlapping interval append"
			);
			if touches(last.interval.hi, interval.lo) && last.targets == targets {
				last.interval.hi = interval.hi;
				return;
			}
		}
		entries.push(IntervalPostEntry { interval, targets });
	}

	/// Adds one target over an interval, splitting existing entries at its endpoints.
	///
	/// # Panics
	///
	/// If the interval is invalid.
	pub fn add(&mut self, interval: Interval, target: State) {
		assert!(
			interval.is_valid(),
			"invalid transition interval {interval:?}"
		);
		if self
			.0
			.last()
			.is_none_or(|last| last.interval.hi < interval.lo)
		{
			Self::push(&mut self.0, interval, SmallStateSet::single(target));
			return;
		}
		let lo = u64::from(interval.lo);
		let end = u64::from(interval.hi) + 1;
		let first = self
			.0
			.partition_point(|e| u64::from(e.interval.hi) + 1 < lo);
		let last = first + self.0[first..].partition_point(|e| u64::from(e.interval.lo) <= end);
		let mut replacement = Vec::with_capacity(last - first + 2);
		let mut cursor = lo;
		for entry in &mut self.0[first..last] {
			let bounds = entry.interval;
			let (left, right) = (u64::from(bounds.lo), u64::from(bounds.hi));
			let mut targets = std::mem::take(&mut entry.targets);
			if right < lo {
				Self::push(&mut replacement, bounds, targets);
				continue;
			}
			if left >= end {
				if cursor < end {
					Self::push(
						&mut replacement,
						Interval::new(cursor as Symbol, interval.hi),
						SmallStateSet::single(target),
					);
					cursor = end;
				}
				Self::push(&mut replacement, bounds, targets);
				continue;
			}
			if targets.contains(target) {
				if cursor < left {
					Self::push(
						&mut replacement,
						Interval::new(cursor as Symbol, bounds.lo - 1),
						SmallStateSet::single(target),
					);
				}
				Self::push(&mut replacement, bounds, targets);
				cursor = (right + 1).min(end);
				continue;
			}
			if left < lo {
				Self::push(
					&mut replacement,
					Interval::new(bounds.lo, interval.lo - 1),
					targets.clone(),
				);
			}
			if cursor < left {
				Self::push(
					&mut replacement,
					Interval::new(cursor as Symbol, bounds.lo - 1),
					SmallStateSet::single(target),
				);
			}
			let trailing = (right >= end).then(|| targets.clone());
			targets.insert(target);
			let overlap_hi = right.min(end - 1);
			Self::push(
				&mut replacement,
				Interval::new(left.max(lo) as Symbol, overlap_hi as Symbol),
				targets,
			);
			cursor = overlap_hi + 1;
			if let Some(trailing) = trailing {
				Self::push(
					&mut replacement,
					Interval::new(end as Symbol, bounds.hi),
					trailing,
				);
			}
		}
		if cursor < end {
			Self::push(
				&mut replacement,
				Interval::new(cursor as Symbol, interval.hi),
				SmallStateSet::single(target),
			);
		}
		self.0.splice(first..last, replacement);
	}

	/// Removes one target over an interval, leaving all other transitions intact.
	///
	/// # Panics
	///
	/// If the interval is invalid.
	pub fn remove(&mut self, interval: Interval, target: State) {
		assert!(
			interval.is_valid(),
			"invalid transition interval {interval:?}"
		);
		let first = self.0.partition_point(|e| e.interval.hi < interval.lo);
		let end = first + self.0[first..].partition_point(|e| e.interval.lo <= interval.hi);
		if !self.0[first..end]
			.iter()
			.any(|e| e.targets.contains(target))
		{
			return;
		}
		let first = first.saturating_sub(1);
		let end = (end + 1).min(self.0.len());
		let mut replacement = Vec::with_capacity(end - first + 2);
		for entry in &mut self.0[first..end] {
			let bounds = entry.interval;
			let mut targets = std::mem::take(&mut entry.targets);
			if !targets.contains(target) || bounds.intersection(interval).is_none() {
				Self::push(&mut replacement, bounds, targets);
				continue;
			}
			if bounds.lo < interval.lo {
				Self::push(
					&mut replacement,
					Interval::new(bounds.lo, interval.lo - 1),
					targets.clone(),
				);
			}
			let trailing = (interval.hi < bounds.hi).then(|| targets.clone());
			targets.remove(target);
			if !targets.is_empty() {
				Self::push(
					&mut replacement,
					Interval::new(bounds.lo.max(interval.lo), bounds.hi.min(interval.hi)),
					targets,
				);
			}
			if let Some(trailing) = trailing {
				Self::push(
					&mut replacement,
					Interval::new(interval.hi + 1, bounds.hi),
					trailing,
				);
			}
		}
		self.0.splice(first..end, replacement);
	}

	/// Adds `offset` to the target states, preserving their order.
	pub fn shift(&mut self, offset: State) {
		for entry in &mut self.0 {
			for target in entry.targets.as_mut_slice() {
				*target += offset;
			}
		}
	}

	/// Checks ordering, disjointness, maximality, and nonempty sorted target sets.
	#[must_use]
	pub fn check_invariants(&self) -> bool {
		self.0.iter().all(|e| {
			e.interval.is_valid()
				&& !e.targets.is_empty()
				&& e.targets.windows(2).all(|p| p[0] < p[1])
		}) && self.0.windows(2).all(|p| {
			p[0].interval.hi < p[1].interval.lo
				&& (!touches(p[0].interval.hi, p[1].interval.lo) || p[0].targets != p[1].targets)
		})
	}
}

impl Deref for IntervalPost {
	type Target = [IntervalPostEntry];

	fn deref(&self) -> &Self::Target {
		self.entries()
	}
}

impl<'a> IntoIterator for &'a IntervalPost {
	type Item = &'a IntervalPostEntry;
	type IntoIter = std::slice::Iter<'a, IntervalPostEntry>;

	fn into_iter(self) -> Self::IntoIter {
		self.iter()
	}
}

/// Builds a canonical state post from unordered, potentially overlapping transitions.
#[derive(Debug, Default)]
pub struct IntervalPostBuilder {
	items: Vec<(Interval, State)>,
	by_end: Vec<(Interval, State)>,
	/// Unique sorted targets covering the current sweep position.
	active: Vec<State>,
	active_count: Vec<usize>,
}

impl IntervalPostBuilder {
	/// Creates an empty builder.
	#[must_use]
	pub const fn new() -> Self {
		Self {
			items: Vec::new(),
			by_end: Vec::new(),
			active: Vec::new(),
			active_count: Vec::new(),
		}
	}

	/// # Panics
	///
	/// If the interval is invalid.
	pub fn add(&mut self, interval: Interval, target: State) {
		assert!(
			interval.is_valid(),
			"invalid transition interval {interval:?}"
		);
		self.items.push((interval, target));
	}

	/// Adds every target over `interval`.
	pub fn add_targets(&mut self, interval: Interval, targets: &[State]) {
		for &target in targets {
			self.add(interval, target);
		}
	}

	/// Adds every transition of `post`.
	pub fn add_post(&mut self, post: &IntervalPost) {
		for entry in post {
			self.add_targets(entry.interval, &entry.targets);
		}
	}

	/// Whether no transitions have been added since the last build.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.items.is_empty()
	}

	/// Leaves the builder empty, retaining its buffers to build the next post.
	pub fn build(&mut self) -> IntervalPost {
		self.items.sort_unstable();
		let post = IntervalPost::from_sorted(self.items.iter().copied()).unwrap_or_else(|| {
			let mut post = IntervalPost::new();
			self.sweep(&mut post);
			post
		});
		self.items.clear();
		self.active.clear();
		post
	}

	fn sweep(&mut self, post: &mut IntervalPost) {
		self.by_end.clear();
		self.by_end.extend_from_slice(&self.items);
		self.by_end.sort_unstable_by_key(|item| item.0.hi);
		let max_target = self
			.items
			.iter()
			.map(|item| item.1 as usize)
			.max()
			.expect("an overlapping sweep has an item");
		let size = self.items.len();
		// Sparse state IDs must not force a count entry per unused state.
		let mut sparse_count =
			(max_target > size.saturating_mul(64)).then(BTreeMap::<State, usize>::new);
		if sparse_count.is_none() && self.active_count.len() <= max_target {
			self.active_count.resize(max_target + 1, 0);
		}
		self.active.clear();
		let (mut next_start, mut next_end) = (0, 0);
		let mut from = 0;
		while next_end < size {
			let end_at = u64::from(self.by_end[next_end].0.hi) + 1;
			let at = if next_start < size {
				u64::from(self.items[next_start].0.lo).min(end_at)
			} else {
				end_at
			};
			if !self.active.is_empty() && from < at {
				post.append(
					Interval::new(from as Symbol, (at - 1) as Symbol),
					SmallStateSet::from_sorted(&self.active),
				);
			}
			while next_start < size && u64::from(self.items[next_start].0.lo) == at {
				let target = self.items[next_start].1;
				let count = match &mut sparse_count {
					Some(counts) => counts.entry(target).or_default(),
					None => &mut self.active_count[target as usize],
				};
				let activate = *count == 0;
				*count += 1;
				if activate {
					let index = self.active.partition_point(|&active| active <= target);
					self.active.insert(index, target);
				}
				next_start += 1;
			}
			while next_end < size && u64::from(self.by_end[next_end].0.hi) + 1 == at {
				let target = self.by_end[next_end].1;
				let count = match &mut sparse_count {
					Some(counts) => counts.entry(target).or_default(),
					None => &mut self.active_count[target as usize],
				};
				*count -= 1;
				if *count == 0 {
					let index = self.active.partition_point(|&active| active < target);
					debug_assert_eq!(self.active.get(index), Some(&target));
					self.active.remove(index);
				}
				next_end += 1;
			}
			from = at;
		}
	}
}

/// A transition from `source` to `target` over every symbol of `interval`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntervalTransition {
	/// Source state.
	pub source: State,
	/// Symbols labelling the transition.
	pub interval: Interval,
	/// Target state.
	pub target: State,
}

/// The interval transition relation, indexed by source state.
#[derive(Clone, Debug, Default)]
pub struct Delta {
	posts: Vec<IntervalPost>,
}

static EMPTY_POST: IntervalPost = IntervalPost::new();
static EMPTY_TARGETS: SmallStateSet = SmallStateSet::new();

impl Delta {
	/// Creates an empty transition relation.
	#[must_use]
	pub const fn new() -> Self {
		Self { posts: Vec::new() }
	}

	/// Creates empty posts for `num_states` states.
	#[must_use]
	pub fn with_states(num_states: usize) -> Self {
		Self {
			posts: vec![IntervalPost::new(); num_states],
		}
	}

	/// The relation of the explicit `delta` over `num_states` states with every symbol replaced by its
	/// `interval`, merging touching intervals with equal targets.
	pub(crate) fn from_explicit(
		delta: &crate::Delta,
		num_states: usize,
		interval: impl Fn(Symbol) -> Interval,
	) -> Self {
		let mut posts = Vec::with_capacity(num_states);
		posts.extend(
			delta
				.posts()
				.iter()
				.map(|post| IntervalPost::from_explicit(post, &interval)),
		);
		posts.resize_with(num_states.max(posts.len()), IntervalPost::new);
		Self { posts }
	}

	/// Creates a relation from source-indexed posts.
	#[must_use]
	pub fn from_posts(posts: Vec<IntervalPost>) -> Self {
		Self { posts }
	}

	/// The number of allocated source posts.
	#[must_use]
	pub fn num_states(&self) -> usize {
		self.posts.len()
	}

	/// The source-indexed posts.
	#[must_use]
	pub fn posts(&self) -> &[IntervalPost] {
		&self.posts
	}

	/// Mutable access to the source-indexed posts.
	pub fn posts_mut(&mut self) -> &mut Vec<IntervalPost> {
		&mut self.posts
	}

	/// Removes all posts and transitions.
	pub fn clear(&mut self) {
		self.posts.clear();
	}

	/// Allocates empty posts through `num_states - 1`, never shrinking.
	pub fn grow_to(&mut self, num_states: usize) {
		if num_states > self.posts.len() {
			self.posts.resize_with(num_states, IntervalPost::new);
		}
	}

	/// The post of `source`, or a shared empty post when unallocated.
	#[must_use]
	pub fn state_post(&self, source: State) -> &IntervalPost {
		self.posts.get(source as usize).unwrap_or(&EMPTY_POST)
	}

	/// The mutable post of `source`, allocating it when necessary.
	pub fn mutable_post(&mut self, source: State) -> &mut IntervalPost {
		self.grow_to(source as usize + 1);
		&mut self.posts[source as usize]
	}

	/// Adds `source -> target` over every symbol of `interval`.
	pub fn add(&mut self, source: State, interval: Interval, target: State) {
		self.grow_to(source.max(target) as usize + 1);
		self.posts[source as usize].add(interval, target);
	}

	/// Removes `source -> target` over every symbol of `interval`.
	pub fn remove(&mut self, source: State, interval: Interval, target: State) {
		if let Some(post) = self.posts.get_mut(source as usize) {
			post.remove(interval, target);
		}
	}

	/// Whether `source` reaches `target` over `symbol`.
	#[must_use]
	pub fn contains(&self, source: State, symbol: Symbol, target: State) -> bool {
		self.state_post(source)
			.find(symbol)
			.is_some_and(|targets| targets.contains(target))
	}

	/// The number of `(source, interval, target)` triples.
	#[must_use]
	pub fn num_transitions(&self) -> usize {
		self.posts.iter().flatten().map(|e| e.targets.len()).sum()
	}

	/// Whether there are no transitions.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.posts.iter().all(|post| post.is_empty())
	}

	/// Iterates transitions in source, interval, and target order.
	pub fn transitions(&self) -> impl Iterator<Item = IntervalTransition> + '_ {
		self.posts.iter().enumerate().flat_map(|(source, post)| {
			post.iter().flat_map(move |entry| {
				entry.targets.iter().map(move |&target| IntervalTransition {
					source: source as State,
					interval: entry.interval,
					target,
				})
			})
		})
	}

	/// Iterates successors of `source`, repeating targets shared by intervals.
	pub fn successor_cursor(&self, source: State) -> impl Iterator<Item = State> + '_ {
		self.state_post(source)
			.iter()
			.flat_map(|e| e.targets.iter().copied())
	}

	/// Whether `source` is its own successor.
	#[must_use]
	pub fn has_self_loop(&self, source: State) -> bool {
		self.state_post(source)
			.iter()
			.any(|entry| entry.targets.contains(source))
	}

	/// Appends `other`, shifting source and target states by `offset`.
	pub fn append_shifted(&mut self, other: &Self, offset: State) {
		self.grow_to(offset as usize);
		self.posts.reserve(other.posts.len());
		self.posts
			.extend(other.posts.iter().cloned().map(|mut post| {
				post.shift(offset);
				post
			}));
	}

	/// Like [`Self::append_shifted`], consuming rather than copying the posts.
	pub fn append_shifted_move(&mut self, mut other: Self, offset: State) {
		self.grow_to(offset as usize);
		if offset != 0 {
			for post in &mut other.posts {
				post.shift(offset);
			}
		}
		self.posts.append(&mut other.posts);
	}

	/// Reverses all transitions without renumbering states.
	#[must_use]
	pub fn reverted(&self, num_states: usize) -> Self {
		let mut offsets = vec![0; num_states.max(self.num_states()) + 1];
		for edge in self.transitions() {
			let end = edge.target as usize + 1;
			if end >= offsets.len() {
				offsets.resize(end + 1, 0);
			}
			offsets[end] += 1;
		}
		for state in 1..offsets.len() {
			offsets[state] += offsets[state - 1];
		}
		let mut moves = vec![(Interval::default(), 0); offsets[offsets.len() - 1]];
		let mut cursors = offsets[..offsets.len() - 1].to_vec();
		for edge in self.transitions() {
			let cursor = &mut cursors[edge.target as usize];
			moves[*cursor] = (edge.interval, edge.source);
			*cursor += 1;
		}
		let mut builder = IntervalPostBuilder::new();
		Self::from_posts(
			offsets
				.windows(2)
				.map(|p| {
					let entering = &mut moves[p[0]..p[1]];
					entering.sort_unstable();
					IntervalPost::from_sorted(entering.iter().copied()).unwrap_or_else(|| {
						builder.items.extend_from_slice(entering);
						builder.build()
					})
				})
				.collect(),
		)
	}

	/// Keeps the states marked `staying`, remapping them by the given ascending renaming.
	#[must_use]
	pub fn defragmented(&self, staying: &[bool], renaming: &[State]) -> Self {
		Self::from_posts(
			self.posts
				.iter()
				.zip(staying)
				.filter(|(_, keep)| **keep)
				.map(|(post, _)| {
					let mut out = IntervalPost::new();
					out.reserve(post.len().min(4));
					for entry in post {
						let mut targets = SmallStateSet::new();
						for &target in &entry.targets {
							if staying.get(target as usize) == Some(&true) {
								targets.push_back(renaming[target as usize]);
							}
						}
						if !targets.is_empty() {
							out.append(entry.interval, targets);
						}
					}
					out
				})
				.collect(),
		)
	}

	/// Keeps and renames selected states in place, like [`Self::defragmented`].
	pub fn defragment(&mut self, staying: &[bool], renaming: &[State]) {
		self.posts.truncate(staying.len());
		let mut source = 0;
		self.posts.retain_mut(|post| {
			let stays = staying[source];
			source += 1;
			if stays {
				post.defragment(staying, renaming);
			}
			stays
		});
	}

	/// Drops trailing posts of states not mentioned by any transition.
	pub fn shrink_to_used(&mut self) {
		if self.posts.last().is_none_or(|post| !post.is_empty()) {
			return;
		}
		let used = self
			.posts
			.iter()
			.enumerate()
			.flat_map(|(source, post)| {
				post.iter()
					.map(move |e| source.max(e.targets[e.targets.len() - 1] as usize) + 1)
			})
			.max()
			.unwrap_or(0);
		self.posts.truncate(used);
	}
}

impl Index<State> for Delta {
	type Output = IntervalPost;

	fn index(&self, source: State) -> &Self::Output {
		self.state_post(source)
	}
}

impl PartialEq for Delta {
	fn eq(&self, other: &Self) -> bool {
		let common = self.posts.len().min(other.posts.len());
		self.posts[..common] == other.posts[..common]
			&& self.posts[common..]
				.iter()
				.chain(&other.posts[common..])
				.all(|post| post.is_empty())
	}
}

impl Eq for Delta {}

/// A nondeterministic finite automaton storing maximal interval posts.
#[derive(Clone, Debug, Default)]
pub struct NfaIntv {
	/// Interval transition relation.
	pub delta: Delta,
	/// Initial states.
	pub initial: SparseSet,
	/// Final states.
	pub final_: SparseSet,
}

impl NfaIntv {
	/// Creates an automaton with no states.
	#[must_use]
	pub const fn new() -> Self {
		Self {
			delta: Delta::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		}
	}

	/// Creates an automaton with `num_states` states and no endpoints or transitions.
	#[must_use]
	pub fn with_states(num_states: usize) -> Self {
		Self {
			delta: Delta::with_states(num_states),
			..Self::new()
		}
	}

	/// The state count, including states mentioned only as endpoints.
	#[must_use]
	pub fn num_states(&self) -> usize {
		self.delta
			.num_states()
			.max(self.initial.domain_size())
			.max(self.final_.domain_size())
	}

	/// # Panics
	///
	/// If all state IDs are used.
	pub fn add_state(&mut self) -> State {
		let state = self.num_states();
		assert!(state < State::MAX as usize, "state space exhausted");
		self.delta.grow_to(state + 1);
		state as State
	}

	/// # Panics
	///
	/// If `state` is the no-state sentinel.
	pub fn add_state_at(&mut self, state: State) -> State {
		assert_ne!(
			state,
			State::MAX,
			"the no-state sentinel cannot become a state"
		);
		self.delta.grow_to(state as usize + 1);
		state
	}

	/// Removes every state, endpoint, and transition.
	pub fn clear(&mut self) {
		self.delta.clear();
		self.initial.clear();
		self.initial.truncate();
		self.final_.clear();
		self.final_.truncate();
	}

	/// Adds a transition over every symbol of `interval`.
	pub fn add_transition(&mut self, source: State, interval: Interval, target: State) {
		self.delta.add(source, interval, target);
	}

	/// Adds a transition over one symbol.
	pub fn add_symbol_transition(&mut self, source: State, symbol: Symbol, target: State) {
		self.add_transition(source, Interval::singleton(symbol), target);
	}

	/// Inserts a nonempty word from `source` to `target`, creating the states inside its path.
	///
	/// # Panics
	/// If the word is empty, an endpoint is out of range, or the state space is exhausted.
	pub fn insert_word(&mut self, source: State, word: &[Symbol], target: State) -> State {
		assert!(!word.is_empty(), "cannot insert an empty word");
		assert!((source as usize) < self.num_states() && (target as usize) < self.num_states());
		if word.len() == 1 {
			self.add_symbol_transition(source, word[0], target);
			return target;
		}
		let mut previous = self.add_state();
		self.add_symbol_transition(source, word[0], previous);
		for &symbol in &word[1..word.len() - 1] {
			let next = self.add_state();
			self.add_symbol_transition(previous, symbol, next);
			previous = next;
		}
		self.add_symbol_transition(previous, word[word.len() - 1], target);
		target
	}

	/// Inserts a nonempty word from `source` to a fresh target and returns the target.
	///
	/// # Panics
	/// If the word is empty or `source` is out of range.
	pub fn insert_word_to_new(&mut self, source: State, word: &[Symbol]) -> State {
		let target = self.add_state();
		self.insert_word(source, word, target)
	}

	/// Converts an explicit NFA, merging adjacent equal posts without losing special labels.
	#[must_use]
	pub fn from_nfa(aut: &Nfa) -> Self {
		Self {
			delta: Delta::from_explicit(&aut.delta, aut.num_states(), Interval::singleton),
			initial: aut.initial.iter().collect(),
			final_: aut.final_.iter().collect(),
		}
	}

	/// Expands each interval symbol by symbol. Use [`AlphabetPartition`] for algorithms
	/// that treat symbols as opaque labels: a whole-alphabet interval has over four billion symbols.
	#[must_use]
	pub fn to_nfa(&self) -> Nfa {
		self.numbered(|interval| (interval.lo, interval.hi))
	}

	fn numbered(&self, numbers: impl Fn(Interval) -> (Symbol, Symbol)) -> Nfa {
		let mut result = Nfa::with_states(self.num_states());
		for (input, output) in self.delta.posts().iter().zip(result.delta.posts_mut()) {
			for entry in input {
				let (lo, hi) = numbers(entry.interval);
				output.extend((lo..=hi).map(|symbol| SymbolPost {
					symbol,
					targets: entry.targets.clone(),
				}));
			}
		}
		result.initial = self.initial.iter().collect();
		result.final_ = self.final_.iter().collect();
		result
	}

	/// The targets from one state under one symbol, without epsilon closure.
	#[must_use]
	pub fn post(&self, state: State, symbol: Symbol) -> &SmallStateSet {
		self.delta[state].find(symbol).unwrap_or(&EMPTY_TARGETS)
	}

	/// Whether `symbol` is the interval NFA epsilon label.
	#[must_use]
	pub const fn is_epsilon(symbol: Symbol) -> bool {
		symbol == EPSILON
	}

	/// Whether there is one initial state and one target per interval entry.
	#[must_use]
	pub fn is_deterministic(&self) -> bool {
		self.initial.len() == 1
			&& self
				.delta
				.posts()
				.iter()
				.flatten()
				.all(|e| e.targets.len() == 1)
	}

	/// Compares initial/final sets and transitions without renumbering states.
	#[must_use]
	pub fn is_identical(&self, other: &Self) -> bool {
		fn same(lhs: &SparseSet, rhs: &SparseSet) -> bool {
			lhs.len() == rhs.len() && lhs.iter().all(|state| rhs.contains(state))
		}
		same(&self.initial, &other.initial)
			&& same(&self.final_, &other.final_)
			&& self.delta == other.delta
	}
}

/// The coarsest partition respecting all given intervals, with the epsilon singleton numbered `EPSILON`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphabetPartition {
	starts: Vec<Symbol>,
}

impl Default for AlphabetPartition {
	fn default() -> Self {
		Self::new(&[], &[])
	}
}

impl AlphabetPartition {
	/// # Panics
	///
	/// If an interval's lower endpoint is above its upper endpoint.
	#[must_use]
	pub fn new(automata: &[&NfaIntv], intervals: &[Interval]) -> Self {
		let mut starts = vec![0, EPSILON];
		for interval in automata
			.iter()
			.flat_map(|aut| aut.delta.posts().iter().flatten().map(|e| e.interval))
			.chain(intervals.iter().copied())
		{
			assert!(
				interval.lo <= interval.hi,
				"AlphabetPartition: interval with lo > hi"
			);
			starts.push(interval.lo);
			if let Some(end) = interval.hi.checked_add(1) {
				starts.push(end);
			}
		}
		starts.sort_unstable();
		starts.dedup();
		Self { starts }
	}

	/// The number of elementary intervals, including epsilon.
	#[must_use]
	pub fn size(&self) -> usize {
		self.starts.len()
	}

	/// The elementary interval number containing `symbol`.
	#[must_use]
	pub fn number(&self, symbol: Symbol) -> Symbol {
		if symbol == EPSILON {
			EPSILON
		} else {
			(self.starts.partition_point(|&lo| lo <= symbol) - 1) as Symbol
		}
	}

	/// # Panics
	///
	/// If `interval` mixes ordinary symbols with epsilon or has reversed bounds.
	#[must_use]
	pub fn numbers(&self, interval: Interval) -> (Symbol, Symbol) {
		assert!(
			interval.is_valid(),
			"AlphabetPartition: invalid interval {interval:?}"
		);
		(self.number(interval.lo), self.number(interval.hi))
	}

	/// # Panics
	///
	/// If the number is not part of this partition.
	#[must_use]
	pub fn interval(&self, number: Symbol) -> Interval {
		if number == EPSILON {
			return Interval::singleton(EPSILON);
		}
		let i = number as usize;
		Interval::new(self.starts[i], self.starts[i + 1] - 1)
	}

	/// The lowest symbol of elementary interval `number`.
	#[must_use]
	pub fn representative(&self, number: Symbol) -> Symbol {
		self.interval(number).lo
	}

	/// Replaces interval labels by their elementary interval numbers.
	#[must_use]
	pub fn to_nfa(&self, aut: &NfaIntv) -> Nfa {
		aut.numbered(|interval| self.numbers(interval))
	}

	/// Replaces elementary numbers by intervals and merges touching equal-target labels.
	#[must_use]
	pub fn from_nfa(&self, aut: &Nfa) -> NfaIntv {
		NfaIntv {
			delta: Delta::from_explicit(&aut.delta, aut.num_states(), |number| {
				self.interval(number)
			}),
			initial: aut.initial.iter().collect(),
			final_: aut.final_.iter().collect(),
		}
	}

	/// The sorted unique elementary numbers covering `intervals`.
	#[must_use]
	pub fn to_symbols(&self, intervals: &[Interval]) -> Vec<Symbol> {
		let mut symbols: Vec<_> = intervals
			.iter()
			.flat_map(|&interval| {
				let (lo, hi) = self.numbers(interval);
				lo..=hi
			})
			.collect();
		symbols.sort_unstable();
		symbols.dedup();
		symbols
	}

	/// Replaces every elementary number in `word` by its lowest concrete symbol.
	#[must_use]
	pub fn to_word(&self, word: &[Symbol]) -> Word {
		word.iter()
			.map(|&number| self.representative(number))
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn overlapping_edits_split_then_restore_the_post() {
		let mut post = IntervalPost::new();
		post.add(Interval::new(0, 100), 5);
		post.add(Interval::new(50, 150), 7);
		assert!(post.check_invariants());
		assert_eq!(post.find(49).unwrap().as_slice(), [5]);
		assert_eq!(post.find(50).unwrap().as_slice(), [5, 7]);
		assert_eq!(post.find(101).unwrap().as_slice(), [7]);
		post.remove(Interval::new(50, 150), 7);
		assert!(post.check_invariants());
		assert_eq!(post.len(), 1);
		assert_eq!(post[0].interval, Interval::new(0, 100));
	}

	#[test]
	fn builder_preserves_multiplicity_until_the_last_overlapping_range_ends() {
		let mut builder = IntervalPostBuilder::new();
		builder.add(Interval::new(50, 150), State::MAX - 1);
		builder.add(Interval::new(0, 100), State::MAX - 1);
		builder.add(Interval::new(50, 120), 9);
		let post = builder.build();
		assert!(post.check_invariants());
		assert!(builder.is_empty());
		assert_eq!(post.find(110).unwrap().as_slice(), [9, State::MAX - 1]);
		assert_eq!(post.find(150).unwrap().as_slice(), [State::MAX - 1]);
		assert_eq!(post.find(151), None);
	}

	#[test]
	fn builder_reuses_active_storage_across_overlapping_builds() {
		let mut builder = IntervalPostBuilder::new();
		builder.add(Interval::new(0, 10), 1);
		builder.add(Interval::new(5, 15), 2);
		let first = builder.build();
		assert_eq!(first.find(7).unwrap().as_slice(), [1, 2]);

		builder.add(Interval::new(20, 25), 3);
		let second = builder.build();
		assert_eq!(second.len(), 1);
		assert_eq!(second[0].interval, Interval::new(20, 25));
		assert_eq!(second[0].targets.as_slice(), [3]);
	}

	#[test]
	fn whole_alphabet_partition_and_special_singletons() {
		let mut aut = NfaIntv::new();
		aut.add_transition(0, Interval::new(0, DONT_CARE - 1), 1);
		aut.add_symbol_transition(0, DONT_CARE, 1);
		aut.add_symbol_transition(0, EPSILON, 1);
		let partition = AlphabetPartition::new(&[&aut], &[Interval::new(5, 20)]);
		let numbered = partition.to_nfa(&aut);
		assert_eq!(numbered.delta.num_transitions(), 5);
		assert!(aut.is_identical(&partition.from_nfa(&numbered)));
		assert_eq!(
			partition.interval(partition.number(DONT_CARE)),
			Interval::singleton(DONT_CARE)
		);
		assert_eq!(partition.interval(EPSILON), Interval::singleton(EPSILON));
	}

	#[test]
	fn trimming_merges_intervals_left_with_equal_targets() {
		// Without the dead state 1, the three middle labels lead to the same targets; [0, 1] leads nowhere.
		let mut aut = NfaIntv::with_states(4);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.add_transition(0, Interval::new(0, 1), 1);
		aut.add_transition(0, Interval::new(2, 9), 2);
		aut.add_transition(0, Interval::new(4, 5), 1);
		aut.add_transition(0, Interval::new(20, 21), 3);
		aut.add_transition(2, Interval::singleton(DONT_CARE - 1), 3);
		aut.add_symbol_transition(2, DONT_CARE, 3);

		let (copied, copied_renaming) = aut.trim_between(None, None);
		let renaming = aut.trim_with_renaming();
		assert_eq!(renaming, [0, State::MAX, 1, 2]);
		assert_eq!(copied_renaming, renaming);
		assert!(aut.is_identical(&copied));
		assert!(aut.delta.posts().iter().all(IntervalPost::check_invariants));
		let intervals = |state: State| -> Vec<Interval> {
			aut.delta[state]
				.iter()
				.map(|entry| entry.interval)
				.collect()
		};
		assert_eq!(intervals(0), [Interval::new(2, 9), Interval::new(20, 21)]);
		assert_eq!(
			intervals(1),
			[
				Interval::singleton(DONT_CARE - 1),
				Interval::singleton(DONT_CARE)
			]
		);
	}
}
