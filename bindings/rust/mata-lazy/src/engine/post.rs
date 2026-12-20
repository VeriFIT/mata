//! The successors of every node, built from those of its children.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::convert;
use std::hash::{BuildHasher, Hash, Hasher};
use std::iter;
use std::mem;
use std::ops::{ControlFlow, Range};
use std::rc::Rc;
use std::slice;
use std::time::Instant;

use hashbrown::HashTable;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHasher};

use super::budget::{Budget, Limit};
use super::cube::{self, BinaryTapes, Cube, Side, bits, low_bits};
use super::dead_end::DeadEndTargets;
use super::exec::Op;
use super::join::{GroupJoin, LetterIndex};
use super::store::{Pair, Store, Tagged};
use super::subset::BranchCube;
use super::{Engine, deep};
use crate::formula::SyncSpec;
use crate::ids::{ExecId, Id, StateId};
use crate::leaf::Leaf;
use crate::symbol::merge;
use crate::{Symbol, Tape};

/// A count or index bounded by the moves of a post.
pub(super) fn index_u32(index: usize) -> u32 {
	u32::try_from(index).expect("a post has fewer than 2^32 moves")
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Target {
	pub(crate) state: StateId,
	pub(crate) accepting: bool,
}

impl Target {
	pub(super) fn of_leaf(leaf: &Leaf, state: StateId) -> Target {
		Target {
			state,
			accepting: leaf.is_final(state),
		}
	}
}

/// One tape of a move. A set denotes every concrete symbol in it, sorted without
/// repetitions. A post labels a single symbol as simple, never as a set, so that
/// a product can index it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TapeLabel {
	Simple(Symbol),
	Set(Rc<[Symbol]>),
}

impl TapeLabel {
	fn set(mut symbols: Vec<Symbol>) -> Option<TapeLabel> {
		symbols.sort_unstable();
		symbols.dedup();
		debug_assert!(symbols.iter().all(|symbol| symbol.is_concrete()));

		match *symbols {
			[] => None,
			[symbol] => Some(TapeLabel::Simple(symbol)),
			_ => Some(TapeLabel::Set(symbols.into())),
		}
	}

	/// The same label, simple if it is a set of one symbol.
	fn simplified(&self) -> TapeLabel {
		match self {
			TapeLabel::Set(symbols) if symbols.len() == 1 => TapeLabel::Simple(symbols[0]),
			label => label.clone(),
		}
	}

	pub(super) fn symbol(&self) -> Symbol {
		match self {
			TapeLabel::Simple(symbol) => *symbol,
			TapeLabel::Set(_) => panic!("a concrete-label join received a set"),
		}
	}

	/// The least symbol by `key`, with `wildcard` for the wildcard.
	pub(super) fn least<K: Ord>(
		&self,
		wildcard: Option<Symbol>,
		key: impl Fn(Symbol) -> K,
	) -> Option<Symbol> {
		match self {
			TapeLabel::Simple(Symbol::ANY) => wildcard,
			TapeLabel::Simple(symbol) => Some(*symbol),
			TapeLabel::Set(symbols) => symbols.iter().copied().min_by_key(|&symbol| key(symbol)),
		}
	}

	/// The concrete `position`-th symbol, where padding and the wildcard each have at most one expansion.
	pub(super) fn symbol_at(&self, universe: &[Symbol], position: usize) -> Option<Symbol> {
		match self {
			TapeLabel::Simple(Symbol::ANY) => universe.get(position).copied(),
			TapeLabel::Simple(symbol) => (position == 0).then_some(*symbol),
			TapeLabel::Set(symbols) => symbols.get(position).copied(),
		}
	}

	pub(super) fn intersects(&self, other: &TapeLabel) -> bool {
		match (self, other) {
			(TapeLabel::Simple(a), TapeLabel::Simple(b)) => merge(*a, *b).is_some(),
			(TapeLabel::Simple(Symbol::ANY), TapeLabel::Set(_))
			| (TapeLabel::Set(_), TapeLabel::Simple(Symbol::ANY)) => true,
			(TapeLabel::Simple(symbol), TapeLabel::Set(symbols))
			| (TapeLabel::Set(symbols), TapeLabel::Simple(symbol)) => {
				symbol.is_concrete() && symbols.binary_search(symbol).is_ok()
			}
			(TapeLabel::Set(a), TapeLabel::Set(b)) => {
				let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
				short
					.iter()
					.any(|symbol| long.binary_search(symbol).is_ok())
			}
		}
	}

	fn intersection(&self, other: &TapeLabel) -> Option<TapeLabel> {
		match (self, other) {
			(TapeLabel::Simple(a), TapeLabel::Simple(b)) => merge(*a, *b).map(TapeLabel::Simple),
			(TapeLabel::Simple(Symbol::ANY), TapeLabel::Set(symbols))
			| (TapeLabel::Set(symbols), TapeLabel::Simple(Symbol::ANY)) => {
				Some(TapeLabel::Set(Rc::clone(symbols)))
			}
			(TapeLabel::Simple(symbol), TapeLabel::Set(symbols))
			| (TapeLabel::Set(symbols), TapeLabel::Simple(symbol)) => (symbol.is_concrete()
				&& symbols.binary_search(symbol).is_ok())
			.then_some(TapeLabel::Simple(*symbol)),
			(TapeLabel::Set(a), TapeLabel::Set(b)) => {
				let mut symbols = Vec::new();
				let (mut i, mut j) = (0, 0);
				while i < a.len() && j < b.len() {
					match a[i].cmp(&b[j]) {
						std::cmp::Ordering::Less => i += 1,
						std::cmp::Ordering::Greater => j += 1,
						std::cmp::Ordering::Equal => {
							symbols.push(a[i]);
							i += 1;
							j += 1;
						}
					}
				}

				TapeLabel::set(symbols)
			}
		}
	}

	/// Splits `part` into the concrete symbols this label covers and those it
	/// does not, or `None` if it covers all or none of them.
	fn split(&self, part: &[Symbol]) -> Option<Split> {
		// The wildcard covers every symbol and epsilon none, and a single symbol does not split.
		if part.len() < 2 || matches!(self, TapeLabel::Simple(Symbol::ANY | Symbol::EPSILON)) {
			return None;
		}

		let covers = |letter: &&Symbol| match self {
			TapeLabel::Simple(symbol) => *letter == symbol,
			TapeLabel::Set(symbols) => symbols.binary_search(letter).is_ok(),
		};
		let count = part.iter().filter(covers).count();
		if count == 0 || count == part.len() {
			return None;
		}

		let (covered, uncovered): (Vec<Symbol>, Vec<Symbol>) = part.iter().partition(covers);
		let split = Split {
			covered: covered.into(),
			uncovered: uncovered.into(),
		};

		Some(split)
	}
}

/// The concrete symbols of a part that a label covers, and those it does not.
struct Split {
	covered: Rc<[Symbol]>,
	uncovered: Rc<[Symbol]>,
}

/// Splits `set` into parts that each of `labels` covers or misses, in the order the labels split them.
pub(super) fn parts<'a>(
	set: &Rc<[Symbol]>,
	labels: impl IntoIterator<Item = &'a TapeLabel>,
) -> Vec<Rc<[Symbol]>> {
	if set.is_empty() {
		return Vec::new();
	}

	let mut parts = vec![Rc::clone(set)];
	let mut next = Vec::new();

	for label in labels {
		// Parts of one symbol split no further.
		if parts.len() == set.len() {
			break;
		}

		for part in parts.drain(..) {
			match label.split(&part) {
				Some(split) => next.extend([split.covered, split.uncovered]),
				None => next.push(part),
			}
		}

		mem::swap(&mut parts, &mut next);
	}

	parts
}

/// Calls `visit` for each concrete tuple of `labels`, without collecting their Cartesian product.
pub(super) fn for_each_concrete(
	universes: &[Rc<[Symbol]>],
	labels: &[TapeLabel],
	mut visit: impl FnMut(&[Symbol]) -> Result<(), Limit>,
) -> Result<(), Limit> {
	debug_assert_eq!(universes.len(), labels.len());
	let mut positions = vec![0; labels.len()];
	let mut tuple: Vec<Symbol> = match labels
		.iter()
		.zip(universes)
		.map(|(label, universe)| label.symbol_at(universe, 0))
		.collect()
	{
		Some(tuple) => tuple,
		None => return Ok(()),
	};

	loop {
		visit(&tuple)?;
		let mut wrapped = true;
		for tape in (0..labels.len()).rev() {
			positions[tape] += 1;
			if let Some(symbol) = labels[tape].symbol_at(&universes[tape], positions[tape]) {
				tuple[tape] = symbol;
				wrapped = false;
				break;
			}

			positions[tape] = 0;
			tuple[tape] = labels[tape]
				.symbol_at(&universes[tape], 0)
				.expect("the first concrete tuple exists");
		}

		if wrapped {
			return Ok(());
		}
	}
}

/// The cost of a letter's row in [`complement_letters`](Engine::complement_letters), in letter tests of the splitter.
const ROW_COST: usize = 2;

/// The cost of the part list that the splitter builds per move, in letter tests.
const MOVE_COST: usize = 8;

/// One child move that overlaps the concrete region being partitioned.
#[derive(Clone, Copy)]
struct ActiveMove<'a> {
	tuple: &'a [TapeLabel],
	target: Target,
}

/// Whether grouping the letters of one tape by the moves that cover them takes fewer letter tests than splitting
/// the `universe` by each move in turn. The splitter binary-searches every letter in each move's set and tests each
/// move against every part; grouping fills a row per letter and sorts the covered letters by their rows.
fn is_grouping_cheaper(universe: usize, active: &[ActiveMove]) -> bool {
	let steps = |len: usize| (usize::BITS - len.leading_zeros()) as usize;
	let mut tests = 0;
	let mut incidences = 0;

	for active_move in active {
		let len = match &active_move.tuple[0] {
			TapeLabel::Simple(Symbol::ANY) => continue,
			TapeLabel::Simple(_) => 1,
			TapeLabel::Set(letters) => letters.len(),
		};

		tests += universe * steps(len);
		incidences += len;
	}

	let parts = universe.min(incidences + 1);
	let split = (MOVE_COST + parts) * active.len() + tests;
	let covered = universe.min(incidences);
	let group = ROW_COST * universe + incidences * steps(universe) + covered * steps(covered);

	group < split
}

/// The order of the parts that the splitter gives two letters, from the moves covering each in order. At the first
/// move that covers one of them only, the covered letter comes first.
fn covered_first(a: &[u32], b: &[u32]) -> Ordering {
	match a.iter().zip(b).find(|(x, y)| x != y) {
		Some((x, y)) => x.cmp(y),
		None => b.len().cmp(&a.len()),
	}
}

/// One child move as a cube, in the region of a binary complement being partitioned.
#[derive(Clone, Copy, Debug)]
struct ActiveCube {
	cube: Cube,
	target: Target,
}

/// The letters of the moves of a post.
#[derive(Clone, Debug)]
enum Letters {
	/// `arity` labels per move.
	Labels(Vec<TapeLabel>),
	/// A cube per move, of a binary node.
	Cubes(Vec<Cube>, BinaryTapes),
}

/// The moves from one macrostate, with symbolic Cartesian labels of `arity` tape labels each.
#[derive(Clone, Debug)]
pub(crate) struct Post {
	arity: usize,
	letters: Letters,
	/// A target's state and whether it accepts, packed by [`pack`](StateId::pack).
	targets: Vec<u32>,
}

impl Post {
	pub(super) fn new(arity: usize) -> Post {
		Post::with_capacity(arity, 0)
	}

	pub(super) fn with_capacity(arity: usize, moves: usize) -> Post {
		Post {
			arity,
			letters: Letters::Labels(Vec::with_capacity(moves * arity)),
			targets: Vec::with_capacity(moves),
		}
	}

	/// The post of a binary node with `moves`.
	pub(super) fn from_cubes(
		tapes: BinaryTapes,
		moves: impl IntoIterator<Item = (Cube, Target)>,
	) -> Post {
		let (cubes, targets) = moves
			.into_iter()
			.map(|(cube, target)| (cube, target.state.pack(target.accepting)))
			.unzip();

		Post {
			arity: tapes.len(),
			letters: Letters::Cubes(cubes, tapes),
			targets,
		}
	}

	pub(crate) fn len(&self) -> usize {
		self.targets.len()
	}

	pub(super) fn wholly_simple(&self) -> bool {
		match &self.letters {
			Letters::Labels(labels) => labels
				.iter()
				.all(|label| matches!(label, TapeLabel::Simple(_))),
			Letters::Cubes(..) => true,
		}
	}

	/// The cube of each move over `tapes`, if every move has one.
	pub(super) fn encoded(&self, tapes: &BinaryTapes) -> Option<Cow<'_, [Cube]>> {
		match &self.letters {
			Letters::Labels(labels) => labels
				.chunks_exact(self.arity)
				.map(|tuple| tapes.encode_labels(tuple))
				.collect::<Option<Vec<Cube>>>()
				.map(Cow::Owned),
			Letters::Cubes(cubes, _) => Some(Cow::Borrowed(cubes)),
		}
	}

	pub(super) fn cubes(&self) -> Option<&[Cube]> {
		match &self.letters {
			Letters::Labels(_) => None,
			Letters::Cubes(cubes, _) => Some(cubes),
		}
	}

	/// The labels of a post that stores labels, as every post built by pushing moves does.
	fn labels(&self) -> &[TapeLabel] {
		match &self.letters {
			Letters::Labels(labels) => labels,
			Letters::Cubes(..) => unreachable!("a cube post is read through its moves"),
		}
	}

	fn labels_mut(&mut self) -> &mut Vec<TapeLabel> {
		match &mut self.letters {
			Letters::Labels(labels) => labels,
			Letters::Cubes(..) => unreachable!("moves are pushed to label posts only"),
		}
	}

	/// The same post with its cubes as labels.
	pub(super) fn labelled(&self) -> Cow<'_, Post> {
		let Letters::Cubes(cubes, tapes) = &self.letters else {
			return Cow::Borrowed(self);
		};

		let labels = cubes.iter().flat_map(|&cube| tapes.labels(cube)).collect();

		Cow::Owned(Post {
			arity: self.arity,
			letters: Letters::Labels(labels),
			targets: self.targets.clone(),
		})
	}

	/// The same moves, each to the target that `retarget` gives, or the limit that it passed.
	pub(super) fn retargeted(
		&self,
		mut retarget: impl FnMut(Target) -> Result<Target, Limit>,
	) -> Result<Post, Limit> {
		let targets = self
			.targets()
			.map(|target| {
				let target = retarget(target)?;
				Ok(target.state.pack(target.accepting))
			})
			.collect::<Result<Vec<u32>, Limit>>()?;

		Ok(Post {
			arity: self.arity,
			letters: self.letters.clone(),
			targets,
		})
	}

	/// Distinct split symbol arrays are charged once by the cache budget.
	pub(super) fn bytes(&self) -> usize {
		let letters = match &self.letters {
			Letters::Labels(labels) => labels.capacity() * size_of::<TapeLabel>(),
			Letters::Cubes(cubes, _) => cubes.capacity() * size_of::<Cube>(),
		};

		size_of::<Post>() + letters + self.targets.capacity() * size_of::<u32>()
	}

	fn shrink_to_fit(&mut self) {
		match &mut self.letters {
			Letters::Labels(labels) => labels.shrink_to_fit(),
			Letters::Cubes(cubes, _) => cubes.shrink_to_fit(),
		}

		self.targets.shrink_to_fit();
	}

	pub(super) fn push(&mut self, tuple: &[Symbol], target: Target) {
		debug_assert_eq!(tuple.len(), self.arity);
		self.labels_mut()
			.extend(tuple.iter().copied().map(TapeLabel::Simple));

		self.targets.push(target.state.pack(target.accepting));
	}

	pub(super) fn push_labels(&mut self, tuple: &[TapeLabel], target: Target) {
		debug_assert_eq!(tuple.len(), self.arity);
		self.labels_mut().extend_from_slice(tuple);
		self.targets.push(target.state.pack(target.accepting));
	}

	/// Pushes a complement region, its one-symbol parts as simple labels.
	fn push_region(&mut self, region: &[TapeLabel], target: Target) {
		debug_assert_eq!(region.len(), self.arity);
		self.labels_mut()
			.extend(region.iter().map(TapeLabel::simplified));

		self.targets.push(target.state.pack(target.accepting));
	}

	pub(super) fn state(&self, index: usize) -> StateId {
		StateId::unpack(self.targets[index])
	}

	pub(super) fn target(&self, index: usize) -> Target {
		Target {
			state: self.state(index),
			accepting: StateId::unpack_accepting(self.targets[index]),
		}
	}

	/// Pushes a move to `pair` unless the post has it; `seen` holds the index and pair of each move.
	fn push_new(
		&mut self,
		seen: &mut HashTable<(u32, Pair)>,
		store: &mut Store,
		tuple: &[TapeLabel],
		pair: Pair,
		accepting: bool,
	) {
		let hash = FxBuildHasher.hash_one((tuple, pair));
		let same =
			|&(index, other): &(u32, Pair)| other == pair && self.tuple(index as usize) == tuple;
		if seen.find(hash, same).is_some() {
			return;
		}

		let rehash = |&(index, other): &(u32, Pair)| {
			FxBuildHasher.hash_one((self.tuple(index as usize), other))
		};
		let index = index_u32(self.len());
		seen.insert_unique(hash, (index, pair), rehash);

		let state = store.intern_pair(pair);
		self.push_labels(tuple, Target { state, accepting });
	}

	pub(super) fn symbol(&self, index: usize, tape: usize) -> Symbol {
		match &self.letters {
			Letters::Labels(labels) => labels[index * self.arity + tape].symbol(),
			Letters::Cubes(cubes, tapes) => tapes.symbol(cubes[index], tape),
		}
	}

	pub(super) fn tuple(&self, index: usize) -> &[TapeLabel] {
		&self.labels()[index * self.arity..(index + 1) * self.arity]
	}

	pub(super) fn targets(&self) -> impl Iterator<Item = Target> {
		(0..self.len()).map(|index| self.target(index))
	}

	pub(super) fn iter(&self) -> impl Iterator<Item = (&[TapeLabel], Target)> {
		(0..self.len()).map(|index| (self.tuple(index), self.target(index)))
	}

	/// The moves one at a time, for callers that need no two of them at once.
	pub(super) fn moves(&self) -> Moves<'_> {
		Moves {
			post: self,
			index: 0,
			decoded: Vec::new(),
		}
	}

	/// The symbol sets that the labels share.
	pub(super) fn sets(&self) -> impl Iterator<Item = &Rc<[Symbol]>> {
		let labels: &[TapeLabel] = match &self.letters {
			Letters::Labels(labels) => labels,
			Letters::Cubes(..) => &[],
		};

		labels.iter().filter_map(|label| match label {
			TapeLabel::Set(symbols) => Some(symbols),
			TapeLabel::Simple(_) => None,
		})
	}

	/// Merges the moves to one target that read the same labels on all tapes but one into one move that reads the
	/// union of their labels there, a tape at a time until no moves merge. Padding merges only with padding, and a
	/// union of the whole `universe` of a tape is the wildcard. Each pass over a tape is a step of `budget`, and a
	/// passed limit stops the merging, which every post may skip.
	pub(super) fn coalesce_labels<'u>(
		&mut self,
		universe: impl Fn(usize) -> &'u [Symbol],
		buffers: &mut MergeBuffers,
		budget: &mut Budget,
	) {
		if !self.is_target_shared(&mut buffers.targets) {
			return;
		}

		loop {
			let mut merged = false;
			for tape in 0..self.arity {
				budget.step(0);
				if budget.passed() {
					return;
				}

				merged |= self.coalesce_tape(tape, universe(tape), buffers);
			}

			// A single tape merges completely in one pass.
			if !merged || self.arity == 1 {
				return;
			}
		}
	}

	/// Whether two moves go to the same target, which a merge needs; `targets` is a buffer.
	fn is_target_shared(&self, targets: &mut Vec<u32>) -> bool {
		if self.len() < 2 {
			return false;
		}

		targets.clear();
		targets.extend_from_slice(&self.targets);
		targets.sort_unstable();

		targets.windows(2).any(|pair| pair[0] == pair[1])
	}

	/// Merges the moves that differ only on `tape`, whose concrete symbols are `universe`; whether any did.
	fn coalesce_tape(
		&mut self,
		tape: usize,
		universe: &[Symbol],
		buffers: &mut MergeBuffers,
	) -> bool {
		let padding = TapeLabel::Simple(Symbol::EPSILON);
		let hash_of = |index: usize| {
			let tuple = self.tuple(index);
			let mut hasher = FxHasher::default();
			hasher.write_u32(self.targets[index]);
			tuple[..tape].hash(&mut hasher);
			tuple[tape + 1..].hash(&mut hasher);
			(tuple[tape] == padding).hash(&mut hasher);

			hasher.finish()
		};
		let mergeable = |first: usize, index: usize| {
			let lhs = self.tuple(first);
			let rhs = self.tuple(index);

			self.targets[first] == self.targets[index]
				&& lhs[..tape] == rhs[..tape]
				&& lhs[tape + 1..] == rhs[tape + 1..]
				&& (lhs[tape] == padding) == (rhs[tape] == padding)
		};

		buffers.table.clear();
		buffers.merges.clear();

		for index in 0..self.len() {
			let hash = hash_of(index);
			let found = buffers.table.find(hash, |&merge| {
				mergeable(buffers.merges[merge as usize].first, index)
			});

			if let Some(&merge) = found {
				let merge = &mut buffers.merges[merge as usize];
				merge.add(&self.tuple(merge.first)[tape], &self.tuple(index)[tape]);

				continue;
			}

			buffers
				.table
				.insert_unique(hash, index_u32(buffers.merges.len()), |&merge| {
					hash_of(buffers.merges[merge as usize].first)
				});

			buffers.merges.push(Merge {
				first: index,
				union: Union::One,
			});
		}

		if buffers.merges.len() == self.len() {
			return false;
		}

		let mut post = Post::with_capacity(self.arity, buffers.merges.len());
		let mut tuple = Vec::with_capacity(self.arity);

		for merge in buffers.merges.drain(..) {
			tuple.clear();
			tuple.extend_from_slice(self.tuple(merge.first));
			if let Some(label) = merge.union.label(universe) {
				tuple[tape] = label;
			}

			post.push_labels(&tuple, self.target(merge.first));
		}

		*self = post;

		true
	}

	/// Sorts the moves by exact structural label and target, without repeats.
	pub(super) fn dedup(&mut self) {
		let order = if self.wholly_simple() {
			// Simple labels sort as their symbols, which compare as numbers.
			let symbols: Vec<Symbol> = self.labels().iter().map(TapeLabel::symbol).collect();

			sorted_unique(self.len(), |index| {
				let tuple = &symbols[index * self.arity..(index + 1) * self.arity];
				(tuple, self.state(index))
			})
		} else {
			sorted_unique(self.len(), |index| (self.tuple(index), self.state(index)))
		};

		if order.iter().copied().eq(0..self.len()) {
			return;
		}

		let mut unique = Post::with_capacity(self.arity, order.len());
		for index in order {
			unique.push_labels(self.tuple(index), self.target(index));
		}

		*self = unique;
	}

	/// The post of a binary node with `moves` sorted by target, where the cubes of each target merge, which drops
	/// repeats. `group` holds the cubes of one target while they merge.
	pub(super) fn coalesced(
		tapes: BinaryTapes,
		moves: &mut [(Cube, Target)],
		group: &mut Vec<Cube>,
	) -> Post {
		let packed = |target: Target| target.state.pack(target.accepting);
		moves.sort_unstable_by_key(cube_move_key);

		let mut cubes = Vec::with_capacity(moves.len());
		let mut targets = Vec::with_capacity(moves.len());

		for run in moves.chunk_by(|lhs, rhs| packed(lhs.1) == packed(rhs.1)) {
			if let [(cube, target)] = run {
				cubes.push(*cube);
				targets.push(packed(*target));

				continue;
			}

			group.clear();
			group.extend(run.iter().map(|&(cube, _)| cube));
			cube::coalesce(group, tapes.len());
			targets.extend(iter::repeat_n(packed(run[0].1), group.len()));
			cubes.extend_from_slice(group);
		}

		Post {
			arity: tapes.len(),
			letters: Letters::Cubes(cubes, tapes),
			targets,
		}
	}
}

/// The order of the moves of a cube post, by target and then by cube.
fn cube_move_key(&(cube, target): &(Cube, Target)) -> (u32, Cube) {
	(target.state.pack(target.accepting), cube)
}

/// Sorts cube moves by [`cube_move_key`], without repeats.
fn dedup_cube_moves(moves: &mut Vec<(Cube, Target)>) {
	moves.sort_unstable_by_key(cube_move_key);
	moves.dedup_by_key(|item| cube_move_key(item));
}

/// From this many buffered moves, a cube join that drops tapes removes the repeated ones, and again each time the
/// buffer doubles, so it does not grow with the pairs that give the same move.
const COMPACT_MOVES: usize = 1 << 16;

/// Buffers of label merges, kept between posts.
#[derive(Debug, Default)]
pub(super) struct MergeBuffers {
	targets: Vec<u32>,
	table: HashTable<u32>,
	merges: Vec<Merge>,
}

/// Moves that merge on a tape.
#[derive(Debug)]
struct Merge {
	/// The first of the moves, whose labels the merged move keeps on the other tapes.
	first: usize,
	union: Union,
}

impl Merge {
	fn add(&mut self, first: &TapeLabel, label: &TapeLabel) {
		if matches!(self.union, Union::One) {
			if label == first {
				return;
			}

			self.union = Union::Symbols(Vec::new());
			self.union.extend(first);
		}

		self.union.extend(label);
	}
}

/// The union of the labels of merging moves on a tape.
#[derive(Debug)]
enum Union {
	/// The label of the first move, while every other move repeats it.
	One,
	Symbols(Vec<Symbol>),
	Wildcard,
}

impl Union {
	fn extend(&mut self, label: &TapeLabel) {
		let Union::Symbols(symbols) = self else {
			return;
		};

		match label {
			TapeLabel::Simple(Symbol::ANY) => *self = Union::Wildcard,
			TapeLabel::Simple(symbol) => symbols.push(*symbol),
			TapeLabel::Set(set) => symbols.extend_from_slice(set),
		}
	}

	/// The merged label over a tape with the concrete symbols `universe`, `None` for the first move's.
	fn label(self, universe: &[Symbol]) -> Option<TapeLabel> {
		match self {
			Union::One => None,
			Union::Wildcard => Some(TapeLabel::Simple(Symbol::ANY)),
			Union::Symbols(mut symbols) => {
				symbols.sort_unstable();
				symbols.dedup();
				if symbols == universe {
					return Some(TapeLabel::Simple(Symbol::ANY));
				}

				TapeLabel::set(symbols)
			}
		}
	}
}

/// A walk over the moves of a post, each as its labels and target.
pub(super) struct Moves<'p> {
	post: &'p Post,
	index: usize,
	/// The labels of the last cube.
	decoded: Vec<TapeLabel>,
}

impl Moves<'_> {
	pub(super) fn next_move(&mut self) -> Option<(&[TapeLabel], Target)> {
		let target = self.next_target()?;
		Some((self.labels(), target))
	}

	/// The target of the next move, for callers that need the labels of only some moves.
	pub(super) fn next_target(&mut self) -> Option<Target> {
		let index = self.index;
		if index == self.post.len() {
			return None;
		}

		self.index += 1;

		Some(self.post.target(index))
	}

	/// The labels of the last move, a cube decoded only now.
	pub(super) fn labels(&mut self) -> &[TapeLabel] {
		let post = self.post;
		let index = self.index - 1;

		match &post.letters {
			Letters::Labels(labels) => &labels[index * post.arity..(index + 1) * post.arity],
			Letters::Cubes(cubes, tapes) => {
				self.decoded.clear();
				self.decoded.extend(tapes.labels(cubes[index]));

				&self.decoded
			}
		}
	}
}

/// The indices below `len` sorted by `key`, the first of each key.
fn sorted_unique<K: Ord>(len: usize, key: impl Fn(usize) -> K) -> Vec<usize> {
	let mut order: Vec<usize> = (0..len).collect();
	order.sort_unstable_by_key(|&index| key(index));
	order.dedup_by_key(|index| key(*index));

	order
}

/// The most moves that the table of new moves of a join is sized for up front.
const SEEN_CAPACITY: usize = 1 << 16;

/// The moves of a post grouped by their letters on some tapes, to join without trying every pair.
#[derive(Debug)]
struct ByKey {
	/// The keys, sorted; the moves of `keys[i]` are `moves[starts[i]..starts[i + 1]]`, in increasing order.
	keys: Vec<u64>,
	starts: Vec<u32>,
	moves: Vec<u32>,
	/// The moves that read the wildcard on a key tape, or sets of more than [`MAX_TUPLES`] letter tuples.
	any: Vec<u32>,
	len: usize,
	/// The keys of a lookup with sets.
	lookup: Vec<u64>,
	/// The lookup that last visited each move, as a move with sets is in several buckets; empty until a lookup
	/// with sets.
	stamps: Vec<u32>,
	stamp: u32,
}

impl ByKey {
	fn new(post: &Post, tapes: &[usize]) -> ByKey {
		let mut keyed: Vec<(u64, u32)> = Vec::with_capacity(post.len());
		let mut any = Vec::new();
		for (index, (tuple, _)) in (0_u32..).zip(post.iter()) {
			if let Some(key) = key(tuple, tapes) {
				keyed.push((key, index));
			} else if !tuple_keys(tuple, tapes, &mut |key| keyed.push((key, index))) {
				any.push(index);
			}
		}

		// Two letter tuples of a move may share a key.
		keyed.sort_unstable();
		keyed.dedup();

		let mut keys = Vec::new();
		let mut starts = Vec::new();
		for (at, &(key, _)) in (0_u32..).zip(&keyed) {
			if keys.last() != Some(&key) {
				keys.push(key);
				starts.push(at);
			}
		}

		starts.push(index_u32(keyed.len()));

		ByKey {
			keys,
			starts,
			moves: keyed.into_iter().map(|(_, index)| index).collect(),
			any,
			len: post.len(),
			lookup: Vec::new(),
			stamps: Vec::new(),
			stamp: 0,
		}
	}

	/// Visits the moves that may merge with the labels of `tuple` on `tapes`, each once.
	fn candidates(&mut self, tuple: &[TapeLabel], tapes: &[usize], mut visit: impl FnMut(usize)) {
		if let Some(key) = key(tuple, tapes) {
			for at in self.bucket(key) {
				visit(self.moves[at] as usize);
			}
		} else if !self.visit_tuples(tuple, tapes, &mut visit) {
			(0..self.len).for_each(visit);
			return;
		}

		for &index in &self.any {
			visit(index as usize);
		}
	}

	/// Visits the moves of the bucket of each letter tuple of `tuple` on `tapes`, each once, unless there are too
	/// many tuples or a label is the wildcard; whether it did.
	fn visit_tuples(
		&mut self,
		tuple: &[TapeLabel],
		tapes: &[usize],
		visit: &mut impl FnMut(usize),
	) -> bool {
		self.lookup.clear();
		if !tuple_keys(tuple, tapes, &mut |key| self.lookup.push(key)) {
			return false;
		}

		if self.stamps.is_empty() {
			self.stamps.resize(self.len, 0);
		}

		// One lookup per left move, so the stamp never wraps.
		self.stamp += 1;

		for &key in &self.lookup {
			for at in self.bucket(key) {
				let index = self.moves[at] as usize;
				if self.stamps[index] != self.stamp {
					self.stamps[index] = self.stamp;
					visit(index);
				}
			}
		}

		true
	}

	/// The positions in `moves` of the moves of `key`.
	fn bucket(&self, key: u64) -> Range<usize> {
		match self.keys.binary_search(&key) {
			Ok(at) => self.starts[at] as usize..self.starts[at + 1] as usize,
			Err(_) => 0..0,
		}
	}
}

/// The most letter tuples that a move with sets is indexed under, or whose buckets a lookup with sets visits; a
/// move with more is a candidate of every lookup, and a lookup with more visits every move.
const MAX_TUPLES: usize = 64;

/// The letters of `tuple` on `tapes` hashed into one number, `None` if one is the wildcard or a set; different
/// letters may still collide.
fn key(tuple: &[TapeLabel], tapes: &[usize]) -> Option<u64> {
	let mut hasher = FxHasher::default();

	for &tape in tapes {
		match &tuple[tape] {
			TapeLabel::Simple(symbol) if *symbol != Symbol::ANY => hasher.write_u32(symbol.value()),
			_ => return None,
		}
	}

	Some(hasher.finish())
}

/// Calls `visit` with the [`key`] of each letter tuple that `tuple` reads on `tapes`, one symbol of each set, unless
/// a label is the wildcard or there are more than [`MAX_TUPLES`]; whether it did.
fn tuple_keys(tuple: &[TapeLabel], tapes: &[usize], visit: &mut impl FnMut(u64)) -> bool {
	let mut count = 1;

	for &tape in tapes {
		count *= match &tuple[tape] {
			TapeLabel::Simple(Symbol::ANY) => return false,
			TapeLabel::Simple(_) => 1,
			TapeLabel::Set(symbols) => symbols.len(),
		};

		if count > MAX_TUPLES {
			return false;
		}
	}

	hash_tuples(tuple, tapes, &FxHasher::default(), visit);

	true
}

/// Calls `visit` with the hash of each letter tuple of `tuple` on `tapes`, continuing `hasher`.
fn hash_tuples(
	tuple: &[TapeLabel],
	tapes: &[usize],
	hasher: &FxHasher,
	visit: &mut impl FnMut(u64),
) {
	let Some((&tape, rest)) = tapes.split_first() else {
		visit(hasher.finish());
		return;
	};

	let symbols = match &tuple[tape] {
		TapeLabel::Simple(symbol) => slice::from_ref(symbol),
		TapeLabel::Set(symbols) => symbols,
	};

	for symbol in symbols {
		let mut hasher = hasher.clone();
		hasher.write_u32(symbol.value());
		hash_tuples(tuple, rest, &hasher, visit);
	}
}

#[derive(Clone, Copy)]
enum Product<'s> {
	Intersection,
	Sync(&'s SyncSpec),
	Diagonal,
}

impl Product<'_> {
	/// Writes the symbolic tuple that `lhs` and `rhs` read together into `out`, if they overlap.
	fn merge(self, lhs: &[TapeLabel], rhs: &[TapeLabel], out: &mut Vec<TapeLabel>) -> bool {
		out.clear();
		match self {
			Product::Intersection => {
				for (a, b) in lhs.iter().zip(rhs) {
					let Some(label) = a.intersection(b) else {
						return false;
					};

					out.push(label);
				}
			}
			Product::Sync(spec) => {
				if !spec
					.pairs
					.iter()
					.all(|pair| lhs[pair.lhs].intersects(&rhs[pair.rhs]))
				{
					return false;
				}

				for tape in &spec.layout {
					let label = match (tape.source, tape.peer) {
						(Tape::Lhs(i), None) => lhs[i].clone(),
						(Tape::Rhs(j), None) => rhs[j].clone(),
						(Tape::Lhs(i), Some(j)) | (Tape::Rhs(j), Some(i)) => lhs[i]
							.intersection(&rhs[j])
							.expect("every synchronized pair overlaps"),
					};

					out.push(label);
				}
			}
			Product::Diagonal => {
				let Some(label) = lhs[0]
					.intersection(&rhs[0])
					.and_then(|label| label.intersection(&rhs[1]))
				else {
					return false;
				};

				out.push(label);
			}
		}

		true
	}
}

/// How a product finds the moves of its right operand that may merge with a left move.
enum Candidates {
	ByKey(ByKey),
	/// Every move of the right operand.
	All(usize),
}

impl Candidates {
	/// The candidates of `right` on `tapes`, indexed by key if `indexed`.
	fn new(right: &Post, tapes: &[usize], indexed: bool) -> Candidates {
		if indexed {
			Candidates::ByKey(ByKey::new(right, tapes))
		} else {
			Candidates::All(right.len())
		}
	}

	/// Visits the moves that may merge with the labels of `tuple` on `tapes`, and maybe others; the caller merges
	/// them.
	fn visit(&mut self, tuple: &[TapeLabel], tapes: &[usize], visit: impl FnMut(usize)) {
		match self {
			Candidates::ByKey(by_key) => by_key.candidates(tuple, tapes, visit),
			Candidates::All(len) => (0..*len).for_each(visit),
		}
	}
}

/// Joins with an index only when trying every pair would cost more than building it.
const INDEX_THRESHOLD: usize = 8;

/// Buffers of the joins, of cube posts and of label merges, kept between posts.
#[derive(Debug, Default)]
pub(crate) struct JoinBuffers {
	tuple: Vec<TapeLabel>,
	dead_ends: DeadEndTargets,
	/// The moves of the operands of a cube join.
	left_sides: Vec<Side>,
	right_sides: Vec<Side>,
	/// The moves of a cube post before they merge.
	cube_moves: Vec<(Cube, Target)>,
	/// The cubes of one target while they merge.
	pub(super) cube_group: Vec<Cube>,
	/// The active moves of a binary complement or subset construction, a range per region being split.
	active_cubes: Vec<ActiveCube>,
	pub(super) branch_cubes: Vec<BranchCube>,
	merge: MergeBuffers,
}

impl Engine<'_> {
	/// The moves from `state` of `node`, or the limit that the query passed while computing them.
	pub(crate) fn post(&mut self, node: ExecId, state: StateId) -> Result<Rc<Post>, Limit> {
		if let Op::Transparent(child) = self.exec.nodes[node].op {
			return self.post(child, state);
		}

		let index = state.index();
		if let Some(Some(post)) = self.posts[node].get(index) {
			if let Some(budget) = &mut self.cache_budget {
				budget.touch(node.index(), state);
			}

			return Ok(Rc::clone(post));
		}

		let (post, nanos) = self.timed(|engine| deep(|| engine.compute_post(node, state)));
		self.post_counts[node] += 1;
		// Past a limit the post may be partial, so it is neither kept nor used.
		let mut post = post?;
		self.stopped()?;
		if !self.cached[node] {
			return Ok(Rc::new(post));
		}

		post.shrink_to_fit();
		let post = Rc::new(post);
		let slots = &mut self.posts[node];
		if slots.len() <= index {
			slots.resize(index + 1, None);
		}

		slots[index] = Some(Rc::clone(&post));
		if let Some(budget) = &mut self.cache_budget {
			let dropped = budget.admit(node.index(), state, nanos, &post);
			self.evict(dropped);
		}

		Ok(post)
	}

	/// Drops the posts that the cache budget evicted.
	pub(super) fn evict(&mut self, dropped: Vec<(usize, StateId)>) {
		for (key, state) in dropped {
			let removed = self.posts[ExecId::new(key)][state.index()].take();
			if let (Some(budget), Some(post)) = (&mut self.cache_budget, &removed) {
				budget.retire(post);
			}
		}
		if let Some(budget) = &mut self.cache_budget {
			budget.reclaim();
		}
	}

	/// Runs `work` and, under a cache budget, times it without the posts it computed, which are cached on their own.
	pub(super) fn timed<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> (T, u64) {
		if self.cache_budget.is_none() {
			return (work(self), 0);
		}

		let start = Instant::now();
		let outer = self.nested_nanos;
		self.nested_nanos = 0;
		let result = work(self);
		let total = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
		let own = total.saturating_sub(self.nested_nanos);
		self.nested_nanos = outer.saturating_add(total);

		(result, own)
	}

	fn compute_post(&mut self, node: ExecId, state: StateId) -> Result<Post, Limit> {
		match self.exec.nodes[node].op.clone() {
			Op::Leaf(leaf) => Ok(self.leaf_post(node, &leaf, state)),
			Op::Union(branches) => self.union_post(node, &branches, state),
			Op::Intersection(a, b) => self.product_post(node, a, b, state, Product::Intersection),
			Op::Sync(a, b, spec) => self.product_post(node, a, b, state, Product::Sync(&spec)),
			Op::Diagonal(u, x) => self.product_post(node, u, x, state, Product::Diagonal),
			Op::Complement(child) => self.complement_post(node, child, state),
			Op::Subset(branches) => self.subset_post(node, &branches, state),
			Op::Identity(child) => self.identity_post(node, child, state),
			Op::Project(child, tapes) => self.project_post(node, child, &tapes, state),
			Op::PadClosure(child, pad) => self.pad_closure_post(node, child, &pad, state),
			Op::Prefixes(child) => self.prefixes_post(node, child, state),
			Op::Explicit { .. } | Op::Transparent(_) => {
				unreachable!("explicit nodes are replaced before the search")
			}
		}
	}

	/// Merges the label moves of `post` of `node`, unless the query passed a limit, as the post is then partial
	/// and dropped.
	fn merge_labels(&mut self, node: ExecId, post: &mut Post) {
		if self.budget.passed() {
			return;
		}

		post.coalesce_labels(
			|tape| self.alphabets.universe(node, tape),
			&mut self.join_buffers.merge,
			&mut self.budget,
		);
	}

	/// The leaf's moves, except those that read the wildcard on a tape with an empty universe.
	fn leaf_post(&mut self, node: ExecId, leaf: &Leaf, state: StateId) -> Post {
		if !leaf.has_padding
			&& let Some(tapes) = &self.binary[node]
		{
			let moves = leaf.moves(state).map(|(tuple, target)| {
				let cube = tapes
					.encode(tuple)
					.expect("a leaf reads only the symbols of its tapes' alphabets");

				(cube, Target::of_leaf(leaf, target))
			});

			return Post::from_cubes(tapes.clone(), moves);
		}

		let arity = self.exec.nodes[node].arity;
		let dead: Vec<usize> = (0..arity)
			.filter(|&tape| {
				leaf.tape_has_any[tape] && self.alphabets.universe(node, tape).is_empty()
			})
			.collect();

		let mut post = Post::with_capacity(arity, leaf.moves(state).len());
		for (tuple, target) in leaf.moves(state) {
			if dead.iter().any(|&tape| tuple[tape] == Symbol::ANY) {
				continue;
			}

			post.push(tuple, Target::of_leaf(leaf, target));
		}

		self.merge_labels(node, &mut post);

		post
	}

	fn union_post(
		&mut self,
		node: ExecId,
		branches: &[ExecId],
		state: StateId,
	) -> Result<Post, Limit> {
		let Tagged { branch, state } = self.stores[node].tagged(state);
		let child = self.post(branches[branch as usize], state)?;
		let start = self.stores[node].len();
		let post = child.retargeted(|target| Ok(self.tagged_target(node, branch, target)))?;
		self.budget.add(self.stores[node].len() - start);

		Ok(post)
	}

	pub(super) fn tagged_target(&mut self, node: ExecId, branch: u32, target: Target) -> Target {
		let state = self.stores[node].intern_tagged(Tagged {
			branch,
			state: target.state,
		});

		Target { state, ..target }
	}

	/// The child's moves with each concrete letter on both tapes. Sets expand on one tape, never as a product.
	fn identity_post(
		&mut self,
		node: ExecId,
		child: ExecId,
		state: StateId,
	) -> Result<Post, Limit> {
		let child_post = self.post(child, state)?;
		let universe = self.alphabets.universe(node, 0);
		let mut post = Post::with_capacity(2, child_post.len());
		let mut moves = child_post.moves();

		while let Some((tuple, target)) = moves.next_move() {
			match &tuple[0] {
				TapeLabel::Simple(Symbol::ANY) => {
					for &symbol in universe.iter() {
						post.push(&[symbol, symbol], target);
					}
				}
				TapeLabel::Set(symbols) => {
					for &symbol in symbols.iter() {
						post.push(&[symbol, symbol], target);
					}
				}
				TapeLabel::Simple(symbol) => post.push(&[*symbol, *symbol], target),
			}
		}

		Ok(post)
	}

	fn project_post(
		&mut self,
		node: ExecId,
		child: ExecId,
		tapes: &[usize],
		state: StateId,
	) -> Result<Post, Limit> {
		let arity = self.exec.nodes[node].arity;
		let child_post = self.post(child, state)?;
		if let Some(cubes) = child_post.cubes()
			&& let Some(binary) = &self.binary[node]
		{
			let moves = cubes
				.iter()
				.zip(child_post.targets())
				.map(|(cube, target)| (cube.project(tapes), target));

			self.join_buffers.cube_moves.clear();
			self.join_buffers.cube_moves.extend(moves);

			let post = Post::coalesced(
				binary.clone(),
				&mut self.join_buffers.cube_moves,
				&mut self.join_buffers.cube_group,
			);

			return Ok(post);
		}

		let mut post = Post::with_capacity(arity, child_post.len());
		let mut projected = Vec::with_capacity(arity);
		let mut moves = child_post.moves();

		while let Some((tuple, target)) = moves.next_move() {
			projected.clear();
			projected.extend(tapes.iter().map(|&tape| tuple[tape].clone()));
			post.push_labels(&projected, target);
		}

		post.dedup();
		self.merge_labels(node, &mut post);

		Ok(post)
	}

	fn product_post(
		&mut self,
		node: ExecId,
		lhs: ExecId,
		rhs: ExecId,
		state: StateId,
		product: Product<'_>,
	) -> Result<Post, Limit> {
		let pair = self.stores[node].pair(state);
		let left = self.post(lhs, pair.lhs)?;
		// A pair steps both operands at once, so it has no moves where its left state has none.
		if left.len() == 0 {
			return Ok(Post::new(self.exec.nodes[node].arity));
		}

		let right = self.post(rhs, pair.rhs)?;
		self.dead_ends.mark_targets(
			&self.exec,
			&self.stores,
			lhs,
			&left,
			&mut self.join_buffers.dead_ends.left,
		);
		self.dead_ends.mark_targets(
			&self.exec,
			&self.stores,
			rhs,
			&right,
			&mut self.join_buffers.dead_ends.right,
		);

		let plan = &self.plans[node];
		let simple = left.wholly_simple() && right.wholly_simple();
		let indexed = !plan.keys.is_empty() && left.len() > 1 && right.len() > INDEX_THRESHOLD;

		if simple
			&& let Product::Sync(spec) = product
			&& let Some(mut post) = self.group_join(node, lhs, &left, &right, spec, indexed)
		{
			self.merge_labels(node, &mut post);
			return Ok(post);
		}

		if let Some(post) = self.cube_join(node, lhs, rhs, &left, &right, product)? {
			return Ok(post);
		}

		let mut post = self.pair_join(node, &left, &right, product, indexed);
		self.merge_labels(node, &mut post);

		Ok(post)
	}

	/// The post by the cube join, where the product and its operands are binary and their moves are cubes.
	fn cube_join(
		&mut self,
		node: ExecId,
		lhs: ExecId,
		rhs: ExecId,
		left: &Post,
		right: &Post,
		product: Product<'_>,
	) -> Result<Option<Post>, Limit> {
		let (Some(binary), Some(left_tapes), Some(right_tapes)) =
			(&self.binary[node], &self.binary[lhs], &self.binary[rhs])
		else {
			return Ok(None);
		};

		let (Some(left_cubes), Some(right_cubes)) =
			(left.encoded(left_tapes), right.encoded(right_tapes))
		else {
			return Ok(None);
		};

		let binary = binary.clone();

		let plan = &self.plans[node];
		self.join_buffers.left_sides.clear();
		self.join_buffers.right_sides.clear();

		match product {
			Product::Intersection => {
				let left_sides = Side::of(&left_cubes, convert::identity, convert::identity);
				let right_sides = Side::of(&right_cubes, convert::identity, convert::identity);
				self.join_buffers.left_sides.extend(left_sides);
				self.join_buffers.right_sides.extend(right_sides);
			}
			Product::Sync(_) => {
				let left_sides = Side::of(
					&left_cubes,
					|cube| cube.project(&plan.left_tapes),
					|cube| cube.gather(plan.left_layout.iter().copied()),
				);
				let right_sides = Side::of(
					&right_cubes,
					|cube| cube.project(&plan.right_tapes),
					|cube| cube.gather(plan.right_layout.iter().copied()),
				);
				self.join_buffers.left_sides.extend(left_sides);
				self.join_buffers.right_sides.extend(right_sides);
			}
			Product::Diagonal => return Ok(None),
		}

		let dead_ends = self.join_buffers.dead_ends.marked();
		let store = &mut self.stores[node];
		let start = store.len();
		let keys = low_bits(plan.keys.len());
		let mut compact_at = COMPACT_MOVES;
		self.join_buffers.cube_moves.clear();

		let flow = cube::join(
			&mut self.join_buffers.left_sides,
			&mut self.join_buffers.right_sides,
			keys,
			&mut |lhs, rhs| {
				self.budget.step(store.len() - start);
				if let Err(limit) = self.budget.check() {
					return ControlFlow::Break(limit);
				}

				let left_target = left.target(lhs.index as usize);
				let right_target = right.target(rhs.index as usize);
				let accepting = left_target.accepting && right_target.accepting;
				if dead_ends.is_some_and(|dead_ends| {
					dead_ends.is_dead(lhs.index as usize, rhs.index as usize, accepting)
				}) {
					return ControlFlow::Continue(());
				}

				let state = store.intern_pair(Pair {
					lhs: left_target.state,
					rhs: right_target.state,
				});
				let cube = lhs.out.intersection(rhs.out);
				let target = Target { state, accepting };
				self.join_buffers.cube_moves.push((cube, target));
				if plan.dedup && self.join_buffers.cube_moves.len() >= compact_at {
					dedup_cube_moves(&mut self.join_buffers.cube_moves);
					compact_at = COMPACT_MOVES.max(2 * self.join_buffers.cube_moves.len());
				}

				ControlFlow::Continue(())
			},
		);

		if let ControlFlow::Break(limit) = flow {
			return Err(limit);
		}

		self.budget.add(store.len() - start);

		let post = Post::coalesced(
			binary,
			&mut self.join_buffers.cube_moves,
			&mut self.join_buffers.cube_group,
		);

		Ok(Some(post))
	}

	/// The post by the group join, where the plan allows it and it looks cheaper than the pair join.
	fn group_join(
		&mut self,
		node: ExecId,
		lhs: ExecId,
		left: &Post,
		right: &Rc<Post>,
		spec: &SyncSpec,
		indexed: bool,
	) -> Option<Post> {
		let plan = self.plans[node].group.as_ref()?;
		let index = plan
			.index
			.get_or_init(|| LetterIndex::new(self.alphabets.universe(lhs, plan.hidden.lhs)))
			.as_ref()?;
		let join = GroupJoin {
			left,
			right,
			spec,
			plan,
			index,
			indexed,
			dead_ends: self.join_buffers.dead_ends.marked(),
		};

		join.run(
			&mut self.stores[node],
			&mut self.budget,
			&mut self.join_scratch,
		)
	}

	/// Merges each left move with the right moves that may merge with it.
	fn pair_join(
		&mut self,
		node: ExecId,
		left: &Post,
		right: &Post,
		product: Product<'_>,
		indexed: bool,
	) -> Post {
		let left = left.labelled();
		let right = right.labelled();
		let plan = &self.plans[node];
		// Sized for one move per left move, as a join that drops tapes has at least as many.
		let capacity = left.len().min(SEEN_CAPACITY);
		let mut seen = plan.dedup.then(|| HashTable::with_capacity(capacity));
		let mut post = Post::with_capacity(self.exec.nodes[node].arity, capacity);
		let mut candidates = Candidates::new(&right, &plan.right_tapes, indexed);
		let store = &mut self.stores[node];
		let start = store.len();
		let dead_ends = self.join_buffers.dead_ends.marked();

		for (left_move, (left_tuple, left_target)) in left.iter().enumerate() {
			self.budget.step(store.len() - start);
			if self.budget.passed() {
				break;
			}

			candidates.visit(left_tuple, &plan.left_tapes, |index| {
				if !product.merge(left_tuple, right.tuple(index), &mut self.join_buffers.tuple) {
					return;
				}

				let right_target = right.target(index);
				let accepting = left_target.accepting && right_target.accepting;
				if dead_ends.is_some_and(|dead_ends| dead_ends.is_dead(left_move, index, accepting))
				{
					return;
				}

				let pair = Pair {
					lhs: left_target.state,
					rhs: right_target.state,
				};
				if let Some(seen) = &mut seen {
					post.push_new(seen, store, &self.join_buffers.tuple, pair, accepting);
				} else {
					let state = store.intern_pair(pair);
					post.push_labels(&self.join_buffers.tuple, Target { state, accepting });
				}
			});
		}

		self.budget.add(store.len() - start);

		post
	}

	/// Partitions the concrete tuples into symbolic Cartesian regions, each to its minimized successor set.
	fn complement_post(
		&mut self,
		node: ExecId,
		child: ExecId,
		state: StateId,
	) -> Result<Post, Limit> {
		let arity = self.exec.nodes[node].arity;
		let members = self.stores[node].set(state).to_vec();
		let universes: Vec<Rc<[Symbol]>> = (0..arity)
			.map(|tape| Rc::clone(self.alphabets.universe(node, tape)))
			.collect();
		if universes.iter().any(|universe| universe.is_empty()) {
			return Ok(Post::new(arity));
		}

		let posts = members
			.iter()
			.map(|&member| self.post(child, member))
			.collect::<Result<Vec<Rc<Post>>, Limit>>()?;

		if let Some(post) = self.cube_complement(node, child, &posts)? {
			return Ok(post);
		}

		let labelled: Vec<Cow<'_, Post>> = posts.iter().map(|post| post.labelled()).collect();
		let mut region: Vec<TapeLabel> = universes.into_iter().map(TapeLabel::Set).collect();
		let active: Vec<ActiveMove> = labelled
			.iter()
			.flat_map(|post| post.iter())
			.filter(|(tuple, _)| !tuple.contains(&TapeLabel::Simple(Symbol::EPSILON)))
			.filter(|(tuple, _)| {
				tuple
					.iter()
					.zip(&region)
					.all(|(label, region)| label.intersects(region))
			})
			.map(|(tuple, target)| ActiveMove { tuple, target })
			.collect();

		let mut post = Post::new(arity);
		let start = self.stores[node].len();
		if let [TapeLabel::Set(universe)] = &region[..]
			&& is_grouping_cheaper(universe.len(), &active)
		{
			self.complement_letters(node, universe, &active, start, &mut post);
		} else {
			self.complement_region(node, &mut region, &active, start, &mut post, 0)?;
		}

		self.budget.add(self.stores[node].len() - start);
		self.merge_labels(node, &mut post);

		Ok(post)
	}

	/// The moves of [`complement_region`](Engine::complement_region) on one tape, in its order, from the letters
	/// grouped by the moves that cover them.
	fn complement_letters(
		&mut self,
		node: ExecId,
		universe: &Rc<[Symbol]>,
		active: &[ActiveMove],
		start: usize,
		post: &mut Post,
	) {
		// The moves covering each letter. A move that reads the same set as an earlier one tells no letters apart from
		// it, so it only follows that one in `next`, and the rows take no more room than the moves and their distinct
		// sets. A wildcard covers all, so it tells no letters apart and joins every group.
		let mut rows = vec![Vec::new(); universe.len()];
		let mut last: FxHashMap<&[Symbol], u32> = FxHashMap::default();
		let mut next: Vec<Option<u32>> = vec![None; active.len()];
		let mut wildcards = Vec::new();

		for (index, active_move) in active.iter().enumerate() {
			let index = index_u32(index);
			let letters = match &active_move.tuple[0] {
				TapeLabel::Simple(Symbol::ANY) => {
					wildcards.push(active_move.target);
					continue;
				}
				TapeLabel::Simple(letter) => slice::from_ref(letter),
				TapeLabel::Set(letters) => match last.insert(letters, index) {
					Some(tail) => {
						next[tail as usize] = Some(index);
						continue;
					}
					None => letters,
				},
			};

			// A letter read twice by one move would split its group.
			debug_assert!(letters.is_sorted_by(|a, b| a < b));

			for letter in letters {
				if let Ok(position) = universe.binary_search(letter) {
					rows[position].push(index);
				}
			}
		}

		// The letters that no move but a wildcard covers are the last group, so only the others are sorted. The sort
		// is stable, so that each group lists its letters in order.
		let (mut covered, uncovered): (Vec<usize>, Vec<usize>) =
			(0..universe.len()).partition(|&letter| !rows[letter].is_empty());
		covered.sort_by(|&a, &b| covered_first(&rows[a], &rows[b]));
		let groups = covered
			.chunk_by(|&a, &b| rows[a] == rows[b])
			.chain((!uncovered.is_empty()).then_some(&uncovered[..]));

		let mut targets = Vec::new();

		for group in groups {
			self.budget.step(self.stores[node].len() - start);
			if self.budget.passed() {
				return;
			}

			let row = &rows[group[0]];
			let moves = row
				.iter()
				.flat_map(|&first| iter::successors(Some(first), |&index| next[index as usize]));

			targets.clone_from(&wildcards);
			targets.extend(moves.map(|index| active[index as usize].target));
			let target = self.complement_target(node, targets.iter().copied());

			let label = match group {
				[letter] => TapeLabel::Simple(universe[*letter]),
				_ if group.len() == universe.len() => TapeLabel::Set(Rc::clone(universe)),
				_ => TapeLabel::Set(group.iter().map(|&letter| universe[letter]).collect()),
			};

			post.push_labels(slice::from_ref(&label), target);
		}
	}

	/// Splits one tape at a time into the minterms of the active moves; no product of tape minterms is built.
	fn complement_region(
		&mut self,
		node: ExecId,
		region: &mut [TapeLabel],
		active: &[ActiveMove],
		start: usize,
		post: &mut Post,
		next_tape: usize,
	) -> Result<(), Limit> {
		self.budget.step(self.stores[node].len() - start);
		if self.budget.passed() {
			return Ok(());
		}

		// Earlier tapes are already disjoint minterms of every active move, so they cannot split again.
		if !active.is_empty() {
			for tape in next_tape..region.len() {
				let TapeLabel::Set(current) = &region[tape] else {
					unreachable!("a complement region is a concrete set on every tape")
				};

				let parts = parts(
					current,
					active.iter().map(|active_move| &active_move.tuple[tape]),
				);

				if parts.len() == 1 {
					continue;
				}

				let previous = region[tape].clone();
				for part in parts {
					region[tape] = TapeLabel::Set(part);
					let next: Vec<ActiveMove> = active
						.iter()
						.filter(|active_move| active_move.tuple[tape].intersects(&region[tape]))
						.copied()
						.collect();
					deep(|| self.complement_region(node, region, &next, start, post, tape + 1))?;
					if self.budget.passed() {
						break;
					}
				}
				region[tape] = previous;

				return Ok(());
			}
		}

		let target =
			self.complement_target(node, active.iter().map(|active_move| active_move.target));
		post.push_region(region, target);

		Ok(())
	}

	/// The complement post by splitting cubes, where the complement is binary and the moves of its members are cubes.
	fn cube_complement(
		&mut self,
		node: ExecId,
		child: ExecId,
		posts: &[Rc<Post>],
	) -> Result<Option<Post>, Limit> {
		let (Some(binary), Some(child_tapes)) = (&self.binary[node], &self.binary[child]) else {
			return Ok(None);
		};

		// Taken out while the region splits, as the split borrows the engine.
		let mut stack = mem::take(&mut self.join_buffers.active_cubes);
		stack.clear();

		for post in posts {
			let Some(cubes) = post.encoded(child_tapes) else {
				self.join_buffers.active_cubes = stack;
				return Ok(None);
			};

			let moves = cubes.iter().zip(post.targets());
			stack.extend(moves.map(|(&cube, target)| ActiveCube { cube, target }));
		}

		let binary = binary.clone();
		let start = self.stores[node].len();
		let mut moves = Vec::new();
		let members = 0..stack.len();
		let split = self.complement_cubes(
			node,
			Cube::default(),
			members,
			&mut stack,
			start,
			&mut moves,
		);
		self.join_buffers.active_cubes = stack;
		split?;
		self.budget.add(self.stores[node].len() - start);

		let post = Post::coalesced(binary, &mut moves, &mut self.join_buffers.cube_group);

		Ok(Some(post))
	}

	/// Splits `region` on the first tape that an active move fixes and it does not, as the label regions split their
	/// tapes in order, and adds a move per part that no active move splits. The active moves are `stack[active]`,
	/// and each part pushes its own above them.
	fn complement_cubes(
		&mut self,
		node: ExecId,
		region: Cube,
		active: Range<usize>,
		stack: &mut Vec<ActiveCube>,
		start: usize,
		moves: &mut Vec<(Cube, Target)>,
	) -> Result<(), Limit> {
		self.budget.step(self.stores[node].len() - start);
		if self.budget.passed() {
			return Ok(());
		}

		let cubes = &stack[active.clone()];
		let fixed = cubes
			.iter()
			.fold(0, |fixed, active_cube| fixed | active_cube.cube.fixed());

		let Some(bit) = bits(fixed & !region.fixed()).next() else {
			let targets = cubes.iter().map(|active_cube| active_cube.target);
			let target = self.complement_target(node, targets);
			moves.push((region, target));

			return Ok(());
		};

		for part in region.halves(bit) {
			let next = stack.len();

			for index in active.clone() {
				if stack[index].cube.intersects(part) {
					stack.push(stack[index]);
				}
			}

			deep(|| self.complement_cubes(node, part, next..stack.len(), stack, start, moves))?;
			stack.truncate(next);
			if self.budget.passed() {
				break;
			}
		}

		Ok(())
	}

	/// The minimized set of the targets of the moves in a complement region, accepting if none of them accepts.
	fn complement_target(
		&mut self,
		node: ExecId,
		targets: impl ExactSizeIterator<Item = Target>,
	) -> Target {
		let Op::Complement(child) = self.exec.nodes[node].op else {
			unreachable!("only complements partition concrete regions")
		};

		let mut successors = Vec::with_capacity(targets.len());
		let mut accepting = true;
		for target in targets {
			successors.push(target.state);
			accepting &= !target.accepting;
		}

		self.subsumption
			.minimize(&self.exec, &self.stores, child, &mut successors);

		let state = self.stores[node].intern_set(&successors);

		Target { state, accepting }
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;
	use std::rc::Rc;
	use std::slice;

	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};

	use super::{ActiveMove, Budget, ByKey, MergeBuffers, Post, TapeLabel, Target};
	use crate::engine::Engine;
	use crate::engine::exec::Op;
	use crate::ids::{Id, StateId};
	use crate::{Automaton, Error, Formula, Options, Symbol};

	fn random_label(rng: &mut StdRng, symbols: u32) -> TapeLabel {
		match rng.random_range(0..8) {
			0 => TapeLabel::Simple(Symbol::ANY),
			1 => TapeLabel::Simple(Symbol::EPSILON),
			2 | 3 => TapeLabel::Simple(Symbol::new(rng.random_range(0..symbols))),
			_ => {
				let set = (0..symbols)
					.filter(|_| rng.random_bool(0.5))
					.map(Symbol::new);

				TapeLabel::set(set.collect()).unwrap_or(TapeLabel::Simple(Symbol::new(0)))
			}
		}
	}

	#[test]
	fn index_candidates() {
		let mut rng = StdRng::seed_from_u64(7);

		for _ in 0..2000 {
			let arity = rng.random_range(1..=3);
			let symbols = rng.random_range(2..=7);
			let tapes: Vec<usize> = (0..arity).filter(|_| rng.random_bool(0.7)).collect();
			let mut right = Post::new(arity);

			for state in 0..rng.random_range(1..40) {
				let tuple: Vec<TapeLabel> = (0..arity)
					.map(|_| random_label(&mut rng, symbols))
					.collect();

				let target = Target {
					state: StateId::new(state),
					accepting: false,
				};
				right.push_labels(&tuple, target);
			}

			let mut index = ByKey::new(&right, &tapes);
			let left_tapes: Vec<usize> = (0..tapes.len()).collect();

			for _ in 0..20 {
				let left: Vec<TapeLabel> = tapes
					.iter()
					.map(|_| random_label(&mut rng, symbols))
					.collect();

				let mut visits = vec![0; right.len()];
				index.candidates(&left, &left_tapes, |at| visits[at] += 1);

				for (at, &count) in visits.iter().enumerate() {
					let tuple = right.tuple(at);
					let compatible = tapes
						.iter()
						.zip(&left)
						.all(|(&tape, label)| label.intersects(&tuple[tape]));

					assert!(count <= 1, "move {at} visited {count} times");
					assert!(!compatible || count == 1, "move {at} not visited");
				}
			}
		}
	}

	/// Each letter tuple of each move with its target, the wildcard read as every symbol of `universe`.
	fn letters(post: &Post, universe: &[Symbol]) -> BTreeSet<(u32, Vec<Symbol>)> {
		let mut letters = BTreeSet::new();

		for (index, (tuple, _)) in post.iter().enumerate() {
			let mut words = vec![Vec::new()];

			for label in tuple {
				let symbols = match label {
					TapeLabel::Simple(Symbol::ANY) => universe.to_vec(),
					TapeLabel::Simple(symbol) => vec![*symbol],
					TapeLabel::Set(set) => set.to_vec(),
				};

				words = words
					.iter()
					.flat_map(|word| {
						symbols
							.iter()
							.map(|&symbol| [&word[..], &[symbol]].concat())
					})
					.collect();
			}

			letters.extend(words.into_iter().map(|word| (post.targets[index], word)));
		}

		letters
	}

	#[test]
	fn label_coalescing() {
		let mut rng = StdRng::seed_from_u64(11);

		for _ in 0..2000 {
			let arity = rng.random_range(1..=3);
			let symbols = rng.random_range(2..=5);
			let universe: Vec<Symbol> = (0..symbols).map(Symbol::new).collect();
			let mut post = Post::new(arity);

			for _ in 0..rng.random_range(0..30) {
				let tuple: Vec<TapeLabel> = (0..arity)
					.map(|_| random_label(&mut rng, symbols))
					.collect();

				let target = Target {
					state: StateId::new(rng.random_range(0..4)),
					accepting: rng.random_bool(0.5),
				};
				post.push_labels(&tuple, target);
			}

			let expected = letters(&post, &universe);
			let mut budget = Budget::new(&Options::new(), None);
			post.coalesce_labels(|_| &universe, &mut MergeBuffers::default(), &mut budget);
			assert_eq!(letters(&post, &universe), expected);

			let labels = post.iter().flat_map(|(tuple, _)| tuple.iter());
			let sets = labels.filter_map(|label| match label {
				TapeLabel::Set(set) => Some(set.iter()),
				TapeLabel::Simple(_) => None,
			});
			assert!(sets.flatten().all(|symbol| symbol.is_concrete()));

			let padding = TapeLabel::Simple(Symbol::EPSILON);

			for first in 0..post.len() {
				for second in first + 1..post.len() {
					let lhs = post.tuple(first);
					let rhs = post.tuple(second);
					let differ: Vec<usize> =
						(0..arity).filter(|&tape| lhs[tape] != rhs[tape]).collect();

					let mergeable = match *differ {
						[] => true,
						[tape] => (lhs[tape] == padding) == (rhs[tape] == padding),
						_ => false,
					};

					assert!(post.targets[first] != post.targets[second] || !mergeable);
				}
			}
		}
	}

	/// A one-tape automaton whose states are all initial and whose state 0 is final.
	struct Nfa {
		finals: Vec<bool>,
		moves: Vec<(u32, Symbol, u32)>,
	}

	impl Automaton for Nfa {
		type State = u32;

		fn arity(&self) -> usize {
			1
		}

		fn initial_states(&self) -> impl IntoIterator<Item = u32> {
			0..u32::try_from(self.finals.len()).expect("few states")
		}

		fn is_final(&self, state: u32) -> bool {
			self.finals[state as usize]
		}

		fn for_each_move(&self, state: u32, mut visit: impl FnMut(&[Symbol], u32)) {
			for &(source, symbol, target) in &self.moves {
				if source == state {
					visit(&[symbol], target);
				}
			}
		}
	}

	/// A label over `0..symbols`, often a single letter or a sparse set, as complements of sparse automata read.
	fn sparse_label(rng: &mut StdRng, symbols: u32) -> TapeLabel {
		let density = match rng.random_range(0..6) {
			0 => return TapeLabel::Simple(Symbol::ANY),
			1 => return TapeLabel::Simple(Symbol::EPSILON),
			2 | 3 => return TapeLabel::Simple(Symbol::new(rng.random_range(0..symbols))),
			4 => (2.0 / f64::from(symbols)).min(1.0),
			_ => rng.random_range(0.0..=1.0),
		};

		let set = (0..symbols)
			.filter(|_| rng.random_bool(density))
			.map(Symbol::new);

		TapeLabel::set(set.collect()).unwrap_or(TapeLabel::Simple(Symbol::new(0)))
	}

	#[test]
	fn letter_groups() -> Result<(), Error> {
		let mut rng = StdRng::seed_from_u64(17);

		for _ in 0..3000 {
			let symbols = rng.random_range(1..=40);
			let states = rng.random_range(1..=6);
			let moves = (0..rng.random_range(0..4 * states))
				.map(|_| {
					let source = rng.random_range(0..states);
					let symbol = Symbol::new(rng.random_range(0..symbols));

					(source, symbol, rng.random_range(0..states))
				})
				.collect();
			let finals = (0..states).map(|state| state == 0 || rng.random_bool(0.5));
			let nfa = Nfa {
				finals: finals.collect(),
				moves,
			};

			let mut formula = Formula::new();
			let leaf = formula.leaf(&nfa)?;
			let complement = formula.complement(leaf)?;
			let node = formula.node(complement)?;
			let mut options = Options::new().alphabet(0..symbols);
			if rng.random_bool(0.2) {
				options = options.max_states(rng.random_range(0..6));
			}

			let mut split = Engine::new(&formula, node, &options, None)?;
			let mut grouped = Engine::new(&formula, node, &options, None)?;
			let root = split.exec.root;
			let Op::Complement(child) = split.exec.nodes[root].op else {
				panic!("the root complements the leaf");
			};

			let Op::Leaf(leaf) = &split.exec.nodes[child].op else {
				panic!("the complement reads a leaf");
			};

			let universe = Rc::clone(split.alphabets.universe(root, 0));
			let region = TapeLabel::Set(Rc::clone(&universe));
			// Some letters past the alphabet too, which no part holds.
			let labels: Vec<TapeLabel> = (0..rng.random_range(0..50))
				.map(|_| sparse_label(&mut rng, symbols + 2))
				.filter(|label| label.intersects(&region))
				.collect();

			// Moves pick their labels from the pool, so that some read the same letters.
			let active: Vec<ActiveMove> = (0..rng.random_range(0..=2 * labels.len()))
				.map(|_| {
					let label = &labels[rng.random_range(0..labels.len())];
					let state = StateId::new(rng.random_range(0..leaf.num_states()));

					ActiveMove {
						tuple: slice::from_ref(label),
						target: Target::of_leaf(leaf, state),
					}
				})
				.collect();

			let mut expected = Post::new(1);
			let mut region = [region];
			split
				.complement_region(root, &mut region, &active, 0, &mut expected, 0)
				.expect("splitting passes limits without an error");

			let mut post = Post::new(1);
			grouped.complement_letters(root, &universe, &active, 0, &mut post);

			assert_eq!(post.labels(), expected.labels());
			assert_eq!(post.targets, expected.targets);
			assert_eq!(grouped.budget.passed(), split.budget.passed());

			let sets = |engine: &Engine<'_>| {
				let store = &engine.stores[root];
				let sets = (0..store.len()).map(|state| store.set(StateId::new(state)).to_vec());

				sets.collect::<Vec<_>>()
			};
			assert_eq!(sets(&grouped), sets(&split));
		}

		Ok(())
	}
}
