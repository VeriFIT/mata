//! Subsumption of macrostates, and the antichain that prunes the search.
//!
//! `s1 ⊑ s2` implies that `s1` accepts a subset of what `s2` accepts. Leaves use their simulation, products
//! compare componentwise, complement sets `S1 ⊑ S2` when every member of `S2` is below a member of `S1`, and subset
//! sets `S1 ⊑ S2` when every member of `S1` is below a member of `S2` in its branch.
//! A macrostate below an explored one cannot reach acceptance first, so the search skips it.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Bound;

use bit_set::BitSet;
use bit_vec::BitVec;
use rustc_hash::{FxHashMap, FxHashSet};
use typed_index_collections::TiVec;

use super::closure::Closures;
use super::deep;
use super::exec::{Exec, LeafRef, Op};
use super::memo::Memo;
use super::store::{Store, Tagged};
use crate::ids::{ExecId, Id, StateId};
use crate::leaf::Leaf;
use crate::simulation::{IDENTITY, Simulation, TimedOut, Until};

/// Comparisons of [`minimize`](Subsumption::minimize) between two reads of the clock.
const CLOCK_COMPARISONS: usize = 4096;

#[derive(Debug)]
pub(crate) struct Subsumption {
	enabled: bool,
	memos: TiVec<ExecId, Memo>,
	closures: Closures,
	/// When the query stops, for computing leaf simulations and for minimizing.
	until: Until,
	/// Whether a simulation or a minimization passed `until`; then leaves without one use the identity.
	late: bool,
	/// The nodes and states that [`rank`](Subsumption::rank) has yet to visit, kept to reuse the memory.
	pending: Vec<(ExecId, StateId)>,
}

impl Subsumption {
	pub(crate) fn new(enabled: bool, num_nodes: usize, until: Until) -> Subsumption {
		Subsumption {
			enabled,
			memos: (0..num_nodes).map(|_| Memo::default()).collect(),
			closures: Closures::new(num_nodes),
			until,
			late: false,
			pending: Vec::new(),
		}
	}

	pub(crate) fn is_late(&self) -> bool {
		self.late
	}

	/// The simulation of `leaf`, computed within `until`; once late, the identity if it has none.
	fn simulation<'l>(&mut self, leaf: &'l Leaf) -> &'l Simulation {
		if !self.late {
			match leaf.simulation(&self.until) {
				Ok(simulation) => return simulation,
				Err(TimedOut) => self.late = true,
			}
		}

		leaf.computed_simulation().unwrap_or(&IDENTITY)
	}

	// `stores` is a `&TiVec`, not a slice, which saves a register through the recursion and measured faster.
	pub(crate) fn subsumed(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		s1: StateId,
		s2: StateId,
	) -> bool {
		if s1 == s2 {
			return true;
		}

		if !self.enabled {
			return false;
		}

		let op = &exec.nodes[node].op;
		if let Op::Leaf(leaf) = op {
			return self.simulation(leaf).le(s1, s2);
		}

		if let Some(child) = op.transparent_child() {
			return self.subsumed(exec, stores, child, s1, s2);
		}

		// A complement over a leaf compares through closures, as fast as a memo lookup, so only what they
		// cannot decide goes to the memo.
		if let Op::Complement(child) = *op
			&& let Op::Leaf(leaf) = &exec.nodes[exec.owner(child)].op
			&& let Some(result) = self.complement_of_leaf(&stores[node], node, leaf, s1, s2)
		{
			return result;
		}

		if let Some(result) = self.memos[node].get(s1, s2) {
			return result;
		}

		let result = deep(|| self.compute(exec, stores, node, s1, s2));
		self.memos[node].insert(s1, s2, result);

		result
	}

	/// `s1 ⊑ s2` for macrostates of the root, which keeps no results, as each pair of them is compared once.
	fn root_subsumed(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		s1: StateId,
		s2: StateId,
	) -> bool {
		let root = exec.owner(exec.root);
		if s1 == s2 || matches!(exec.nodes[root].op, Op::Leaf(_)) {
			return self.subsumed(exec, stores, root, s1, s2);
		}

		if let Op::Complement(child) = exec.nodes[root].op
			&& let Op::Leaf(leaf) = &exec.nodes[exec.owner(child)].op
			&& let Some(result) = self.complement_of_leaf(&stores[root], root, leaf, s1, s2)
		{
			return result;
		}

		deep(|| self.compute(exec, stores, root, s1, s2))
	}

	fn compute(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		s1: StateId,
		s2: StateId,
	) -> bool {
		let store = &stores[node];
		match exec.nodes[node].op {
			Op::Union(ref branches) => {
				self.tagged_subsumed(exec, stores, branches, store.tagged(s1), store.tagged(s2))
			}
			Op::Intersection(a, b) | Op::Sync(a, b, _) | Op::Diagonal(a, b) => {
				let (smaller, larger) = (store.pair(s1), store.pair(s2));

				self.subsumed(exec, stores, a, smaller.lhs, larger.lhs)
					&& self.subsumed(exec, stores, b, smaller.rhs, larger.rhs)
			}
			Op::Complement(child) => {
				let (larger, smaller) = (store.set(s1), store.set(s2));

				// Sound but incomplete, as it misses two members of `smaller` below one member of `larger`.
				smaller.len() <= larger.len()
					&& smaller.iter().all(|&x| {
						larger
							.iter()
							.any(|&y| self.subsumed(exec, stores, child, x, y))
					})
			}
			// A set accepts what its members accept.
			Op::Subset(ref branches) => {
				let (smaller, larger) = (store.subset(s1), store.subset(s2));

				smaller.iter().all(|&x| {
					larger
						.iter()
						.any(|&y| self.tagged_subsumed(exec, stores, branches, x, y))
				})
			}
			// The same tag (the padding step, or whether a last-step macrostate
			// accepts), and the child's states compare.
			Op::PadClosure(child, _) => {
				let (smaller, larger) = (store.tagged(s1), store.tagged(s2));

				smaller.branch == larger.branch
					&& self.subsumed(exec, stores, child, smaller.state, larger.state)
			}
			_ => unreachable!("leaves and transparent nodes are handled above"),
		}
	}

	/// `x ⊑ y` for states tagged with their branch of `branches`.
	fn tagged_subsumed(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		branches: &[ExecId],
		x: Tagged,
		y: Tagged,
	) -> bool {
		x.branch == y.branch
			&& self.subsumed(exec, stores, branches[x.branch as usize], x.state, y.state)
	}

	/// `s1 ⊑ s2` for the complement `node` over `leaf`, by subset or closure; `None` if `s1` gets no closure.
	fn complement_of_leaf(
		&mut self,
		store: &Store,
		node: ExecId,
		leaf: &Leaf,
		s1: StateId,
		s2: StateId,
	) -> Option<bool> {
		let (larger, smaller) = (store.set(s1), store.set(s2));
		if smaller.len() > larger.len() {
			return Some(false);
		}

		let simulation = self.simulation(leaf);
		if simulation.is_identity() {
			return Some(smaller.iter().all(|x| larger.binary_search(x).is_ok()));
		}

		let rows = simulation.downward_rows()?;
		let closure = self.closures.get_or_build(node, store, s1, rows)?;

		Some(smaller.iter().all(|&x| closure.contains(x)))
	}

	/// Sorts `set` and drops the members below another; past the deadline it keeps those it has not compared.
	pub(crate) fn minimize(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		set: &mut Vec<StateId>,
	) {
		// The states of a leaf compare by its simulation alone, so it is looked
		// up once, not per pair.
		if self.enabled
			&& let Op::Leaf(leaf) = &exec.nodes[exec.owner(node)].op
			&& set.iter().any(|&member| member != set[0])
		{
			let simulation = self.simulation(leaf);
			self.keep_maximal_states(simulation, leaf.num_states(), set);

			return;
		}

		set.sort_unstable();
		set.dedup();
		if self.enabled && set.len() > 1 {
			self.keep_maximal(exec, stores, node, set);
		}
	}

	/// Replaces `set`, states of a leaf, by its distinct members below no other by
	/// `simulation`, sorted by state.
	fn keep_maximal_states(
		&mut self,
		simulation: &Simulation,
		states: usize,
		set: &mut Vec<StateId>,
	) {
		// Under the identity no member is below another.
		let Some(order) = simulation.above_order() else {
			set.sort_unstable();
			set.dedup();

			return;
		};

		// The members in the order, fewest states above first. Reading them from
		// bits, like the kept states below, costs one comparison instead of a sort.
		let mut places: BitVec<u64> = BitVec::from_elem_general(states, false);
		for member in set.iter() {
			places.set(order.places[member.index()], true);
		}

		let places = BitSet::from_bit_vec_general(places);

		// A kept state below a later member with as many states above has the same
		// states above it, so the member is below the kept state as well. A member
		// is thus maximal when no kept state is above it, and kept states never
		// leave.
		let mut kept: BitVec<u64> = BitVec::from_elem_general(states, false);
		let words = kept.storage().len();
		let mut compared = 0;

		for place in &places {
			let member = order.states[place];
			self.read_clock(&mut compared);
			// Past the deadline the query fails anyway, so the rest stay without
			// comparisons.
			if self.late || !simulation.above_any(member, &kept) {
				kept.set(member.index(), true);
			}

			compared += words;
		}

		set.clear();
		set.extend(BitSet::from_bit_vec_general(kept).iter().map(StateId::new));
	}

	/// Replaces `set` by its members below no other, sorted by state.
	fn keep_maximal(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		set: &mut Vec<StateId>,
	) {
		// In decreasing rank a member can only be below a kept one, and only
		// cover kept ones of its rank.
		let ranked = by_rank(set, |member| self.rank(exec, stores, node, member));
		let mut kept: Vec<(i64, StateId)> = Vec::with_capacity(ranked.len());
		let mut compared = 0;

		for (rank, member) in ranked {
			self.read_clock(&mut compared);
			// Past the deadline the query fails anyway, so the rest stay without comparisons.
			if self.late {
				kept.push((rank, member));

				continue;
			}

			compared += kept.len();
			if kept
				.iter()
				.any(|&(_, other)| self.subsumed(exec, stores, node, member, other))
			{
				continue;
			}

			// Kept members come in decreasing rank, and only those of this rank
			// can be below this one.
			let same = kept.partition_point(|&(other_rank, _)| other_rank > rank);
			kept.extract_if(same.., |&mut (_, other)| {
				self.subsumed(exec, stores, node, other, member)
			})
			.for_each(drop);
			kept.push((rank, member));
		}

		set.clear();
		set.extend(kept.iter().map(|&(_, member)| member));
		set.sort_unstable();
	}

	/// Reads the clock once `compared`, the comparisons since it was last read,
	/// reaches [`CLOCK_COMPARISONS`].
	fn read_clock(&mut self, compared: &mut usize) {
		if *compared >= CLOCK_COMPARISONS {
			*compared = 0;
			if self.until.passed() {
				self.late = true;
			}
		}
	}

	/// A number that `⊑` never decreases, so `s1 ⊑ s2` implies `rank(s1) <= rank(s2)`.
	fn rank(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		state: StateId,
	) -> i64 {
		// A walk without recursion, as products can be deeper than the stack.
		self.pending.push((node, state));
		let mut rank = 0;

		while let Some((node, state)) = self.pending.pop() {
			let node = exec.owner(node);
			let store = &stores[node];
			match exec.nodes[node].op {
				// The states above a state are above every state below it.
				Op::Leaf(ref leaf) => rank += above_rank(self.simulation(leaf).count_above(state)),
				Op::Union(ref branches) => {
					let tagged = store.tagged(state);
					self.pending
						.push((branches[tagged.branch as usize], tagged.state));
				}
				Op::Intersection(a, b) | Op::Sync(a, b, _) | Op::Diagonal(a, b) => {
					let pair = store.pair(state);
					// The left one first, as the leaves may compute their simulations in this order.
					self.pending.push((b, pair.rhs));
					self.pending.push((a, pair.lhs));
				}
				// A set is only below sets that are not larger.
				Op::Complement(_) => {
					rank -= i64::try_from(store.set(state).len()).unwrap_or(i64::MAX);
				}
				Op::PadClosure(child, _) => self.pending.push((child, store.tagged(state).state)),
				// Sets compare member by member, which no sum of ranks follows.
				Op::Subset(_) => {}
				_ => unreachable!("owners are not transparent"),
			}
		}

		rank
	}
}

/// The members of `set` with their ranks, in decreasing rank and then by state.
fn by_rank(set: &[StateId], mut rank: impl FnMut(StateId) -> i64) -> Vec<(i64, StateId)> {
	let mut ranked: Vec<_> = set.iter().map(|&member| (rank(member), member)).collect();
	ranked.sort_unstable_by_key(|&(rank, member)| (Reverse(rank), member));

	ranked
}

/// The rank of a leaf state with `above` states above it. A state below another
/// has every state above that one above it too, so it ranks no higher.
fn above_rank(above: usize) -> i64 {
	-i64::try_from(above).unwrap_or(i64::MAX)
}

/// The group and size under which the antichain keeps a root macrostate.
#[derive(Clone, Copy, Debug)]
struct Fingerprint {
	group: StateId,
	size: u32,
}

/// How root macrostates are grouped, so that a new one is compared with few antichain members.
#[derive(Debug)]
enum Shape<'f> {
	All,
	/// A union root, where only macrostates of the same branch compare.
	Branch {
		owner: ExecId,
	},
	/// A complement root, where a set can only be below sets that are not larger.
	Size {
		owner: ExecId,
	},
	/// A product with a complement on one side, grouped by the state of the other operand and the size of the
	/// complement's set.
	Pair {
		owner: ExecId,
		complement: ExecId,
		/// Whether the complement is the product's right operand.
		rhs: bool,
		/// The other operand if it is a leaf, so that related states are compared too.
		leaf: Option<LeafRef<'f>>,
	},
	/// Another product whose left operands lead down to a leaf, grouped by the state of that leaf.
	Leftmost {
		/// The products from the root's owner down to the leaf.
		spine: Vec<ExecId>,
		leaf: LeafRef<'f>,
	},
}

/// The products from `owner` down its left operands, and the leaf they end at, if they do.
fn left_spine<'f>(exec: &Exec<'f>, owner: ExecId) -> Option<(Vec<ExecId>, LeafRef<'f>)> {
	let mut spine = Vec::new();
	let mut node = owner;
	loop {
		match &exec.nodes[node].op {
			Op::Intersection(a, _) | Op::Sync(a, _, _) | Op::Diagonal(a, _) => {
				spine.push(node);
				node = exec.owner(*a);
			}
			Op::Leaf(leaf) => return Some((spine, leaf.clone())),
			_ => return None,
		}
	}
}

/// A macrostate in the antichain, and the number of steps in which the search reached it.
#[derive(Clone, Copy, Debug)]
struct Member {
	state: StateId,
	depth: usize,
}

#[derive(Debug)]
pub(crate) struct Antichain<'f> {
	shape: Shape<'f>,
	/// Whether a member prunes only macrostates reached in at least as many steps, which a search bounded in length
	/// or by the fewest steps needs.
	by_depth: bool,
	alive: FxHashSet<StateId>,
	/// The members by group, then size; no group or size without members.
	buckets: FxHashMap<StateId, BTreeMap<u32, Vec<Member>>>,
	/// The groups that may hold members above, and below, the macrostate being inserted.
	above: Vec<StateId>,
	below: Vec<StateId>,
}

impl<'f> Antichain<'f> {
	pub(crate) fn new(exec: &Exec<'f>, by_depth: bool) -> Antichain<'f> {
		let owner = exec.owner(exec.root);
		let shape = match exec.nodes[owner].op {
			Op::Union(_) => Shape::Branch { owner },
			Op::Complement(_) => Shape::Size { owner },
			Op::Intersection(a, b) | Op::Sync(a, b, _) | Op::Diagonal(a, b) => {
				let complement = if matches!(exec.nodes[exec.owner(b)].op, Op::Complement(_)) {
					Some((exec.owner(b), true))
				} else if matches!(exec.nodes[exec.owner(a)].op, Op::Complement(_)) {
					Some((exec.owner(a), false))
				} else {
					None
				};

				if let Some((complement, rhs)) = complement {
					let leaf = match &exec.nodes[exec.owner(if rhs { a } else { b })].op {
						Op::Leaf(leaf) => Some(leaf.clone()),
						_ => None,
					};

					Shape::Pair {
						owner,
						complement,
						rhs,
						leaf,
					}
				} else if let Some((spine, leaf)) = left_spine(exec, owner) {
					Shape::Leftmost { spine, leaf }
				} else {
					Shape::All
				}
			}
			_ => Shape::All,
		};

		Antichain {
			shape,
			by_depth,
			alive: FxHashSet::default(),
			buckets: FxHashMap::default(),
			above: Vec::new(),
			below: Vec::new(),
		}
	}

	pub(crate) fn is_pruned(&self, state: StateId) -> bool {
		!self.alive.contains(&state)
	}

	/// Unless a member subsumes `state`, reached in `depth` steps, adds it and drops the members it subsumes; returns
	/// whether it did. By depth, only members reached in at most `depth` steps count, and only those reached in at
	/// least `depth` steps are dropped, so `state` may replace itself as a member reached in more steps.
	pub(crate) fn insert(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		subsumption: &mut Subsumption,
		state: StateId,
		depth: usize,
	) -> bool {
		let by_depth = self.by_depth;
		let Fingerprint { group, size } = self.fingerprint(stores, state);
		// Under `All` and `Leftmost` every size is 0.
		let same = (Bound::Included(size), Bound::Included(size));
		let (check, remove) = match self.shape {
			Shape::All | Shape::Branch { .. } | Shape::Leftmost { .. } => (same, same),
			Shape::Size { .. } | Shape::Pair { .. } => (
				(Bound::Unbounded, Bound::Included(size)),
				(Bound::Included(size), Bound::Unbounded),
			),
		};

		self.relate(subsumption, group);
		for &upper in &self.above {
			let Some(sizes) = self.buckets.get(&upper) else {
				continue;
			};

			for (_, members) in sizes.range(check) {
				if members.iter().any(|member| {
					(!by_depth || member.depth <= depth)
						&& subsumption.root_subsumed(exec, stores, state, member.state)
				}) {
					return false;
				}
			}
		}

		for &lower in &self.below {
			let Some(sizes) = self.buckets.get_mut(&lower) else {
				continue;
			};

			let mut emptied = false;
			for (_, members) in sizes.range_mut(remove) {
				let covered = members.extract_if(.., |member| {
					(!by_depth || depth <= member.depth)
						&& subsumption.root_subsumed(exec, stores, member.state, state)
				});
				for member in covered {
					self.alive.remove(&member.state);
				}

				emptied |= members.is_empty();
			}

			if emptied {
				sizes.retain(|_, members| !members.is_empty());
				if sizes.is_empty() {
					self.buckets.remove(&lower);
				}
			}
		}

		self.alive.insert(state);
		self.buckets
			.entry(group)
			.or_default()
			.entry(size)
			.or_default()
			.push(Member { state, depth });

		true
	}

	/// Sets `above` and `below` to the groups that may hold members above and below a macrostate of `group`.
	fn relate(&mut self, subsumption: &mut Subsumption, group: StateId) {
		self.above.clear();
		self.below.clear();

		// Products compare componentwise, so related members are in groups that the leaf relates to `group`.
		// While every member is in `group`, the leaf's simulation, which can take seconds, is not computed.
		let simulation = match &self.shape {
			Shape::Pair {
				leaf: Some(leaf), ..
			}
			| Shape::Leftmost { leaf, .. }
				if self.buckets.keys().any(|&other| other != group) =>
			{
				subsumption.simulation(leaf)
			}
			_ => &IDENTITY,
		};

		// The identity relates `group` only to itself.
		let Some(upward) = simulation.upward(group) else {
			self.above.push(group);
			self.below.push(group);

			return;
		};

		// From the leaf's relation, or from the antichain's groups when those are fewer.
		let groups = || self.buckets.keys().copied();
		if simulation.count_above(group) <= self.buckets.len() {
			self.above.extend(upward);
		} else {
			self.above
				.extend(groups().filter(|&other| simulation.le(group, other)));
		}

		if let Some(downward) = simulation.downward(group) {
			// One more state than there are groups is enough to choose the groups.
			self.below.extend(downward.take(self.buckets.len() + 1));
			if self.below.len() <= self.buckets.len() {
				return;
			}

			self.below.clear();
		}

		self.below
			.extend(groups().filter(|&other| simulation.le(other, group)));
	}

	fn fingerprint(&self, stores: &TiVec<ExecId, Store>, state: StateId) -> Fingerprint {
		let size = |members: &[StateId]| u32::try_from(members.len()).unwrap_or(u32::MAX);

		match self.shape {
			Shape::All => Fingerprint {
				group: StateId::new(0),
				size: 0,
			},
			Shape::Branch { owner } => Fingerprint {
				group: StateId::new(0),
				size: stores[owner].tagged(state).branch,
			},
			Shape::Size { owner } => Fingerprint {
				group: StateId::new(0),
				size: size(stores[owner].set(state)),
			},
			Shape::Pair {
				owner,
				complement,
				rhs,
				..
			} => {
				let pair = stores[owner].pair(state);
				let (group, complement_state) = if rhs {
					(pair.lhs, pair.rhs)
				} else {
					(pair.rhs, pair.lhs)
				};

				Fingerprint {
					group,
					size: size(stores[complement].set(complement_state)),
				}
			}
			Shape::Leftmost { ref spine, .. } => Fingerprint {
				group: spine
					.iter()
					.fold(state, |state, &node| stores[node].pair(state).lhs),
				size: 0,
			},
		}
	}
}
