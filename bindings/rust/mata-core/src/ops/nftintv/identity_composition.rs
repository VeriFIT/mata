//! Native composition of one- and two-level NFTs with identity jumps.

use std::collections::{BTreeMap, HashMap};

use super::composition::{CompositionNormalization, InvalidComposition};
use super::{projection, reduce, structural};
use crate::nfaintv::{Delta, Interval, IntervalPost, IntervalPostEntry};
use crate::nft::DEFAULT_LEVEL;
use crate::{EPSILON, Level, Levels, NftIntv, SparseSet, State, Symbol};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
	Chain,
	Parallel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
	Top,
	LhsMid,
	RhsMid,
	BothMid,
	Pending,
}

#[derive(Clone, Copy, Debug)]
struct Node {
	kind: Kind,
	first: State,
	second: State,
	pending: Interval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
	Mid,
	Jump,
	Done,
}

struct Composer<'a> {
	lhs: &'a NftIntv,
	rhs: &'a NftIntv,
	shape: Shape,
	project_out: bool,
	lhs_free: bool,
	rhs_free: bool,
	num_lhs_states: State,
	num_rhs_states: State,
	num_levels: usize,
	nodes: Vec<Node>,
	posts: Vec<Vec<(Interval, State)>>,
	worklist: Vec<State>,
	maps: HashMap<(Kind, State, State), State>,
	pending: BTreeMap<(State, State, Symbol, Symbol), State>,
	initial: SparseSet,
	final_: SparseSet,
}

impl<'a> Composer<'a> {
	fn new(lhs: &'a NftIntv, rhs: &'a NftIntv, shape: Shape, project_out: bool) -> Self {
		let lhs_free = lhs.levels.num_levels == 2;
		let rhs_free = rhs.levels.num_levels == 2;
		let num_levels = usize::from(lhs_free) + usize::from(rhs_free) + usize::from(!project_out);
		assert!(if shape == Shape::Chain {
			lhs_free
		} else {
			rhs_free
		});
		assert!(!project_out || num_levels == 2);
		Self {
			lhs,
			rhs,
			shape,
			project_out,
			lhs_free,
			rhs_free,
			num_lhs_states: lhs.num_states() as State,
			num_rhs_states: rhs.num_states() as State,
			num_levels,
			nodes: Vec::new(),
			posts: Vec::new(),
			worklist: Vec::new(),
			maps: HashMap::new(),
			pending: BTreeMap::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		}
	}

	fn run(mut self) -> NftIntv {
		let lhs_roots: Vec<_> = self.lhs.initial.iter().collect();
		let rhs_roots: Vec<_> = self.rhs.initial.iter().collect();
		for lhs_root in lhs_roots {
			for &rhs_root in &rhs_roots {
				let root = self.top(lhs_root, rhs_root);
				self.initial.insert(root);
			}
		}
		while let Some(source) = self.worklist.pop() {
			self.expand(source);
		}
		let levels = Levels {
			levels: self
				.nodes
				.iter()
				.map(|node| self.level_of_kind(node.kind))
				.collect(),
			num_levels: self.num_levels,
		};
		let mut delta = Delta::with_states(self.nodes.len());
		for (source, post) in self.posts.into_iter().enumerate() {
			for (label, target) in post {
				delta.add(source as State, label, target);
			}
		}
		NftIntv {
			delta,
			initial: self.initial,
			final_: self.final_,
			levels,
		}
	}

	fn level_of_kind(&self, kind: Kind) -> Level {
		match kind {
			Kind::Top => 0,
			Kind::LhsMid | Kind::BothMid => 1,
			_ => (self.num_levels - 1) as Level,
		}
	}

	fn state_for(&mut self, kind: Kind, first: State, second: State, pending: Interval) -> State {
		let slot = self.nodes.len() as State;
		self.nodes.push(Node {
			kind,
			first,
			second,
			pending,
		});
		self.posts.push(Vec::new());
		self.worklist.push(slot);
		slot
	}

	fn state(&mut self, kind: Kind, first: State, second: State) -> State {
		if let Some(&state) = self.maps.get(&(kind, first, second)) {
			return state;
		}
		let state = self.state_for(kind, first, second, Interval::default());
		self.maps.insert((kind, first, second), state);
		state
	}

	fn top(&mut self, q: State, p: State) -> State {
		let result = self.state(Kind::Top, q, p);
		if self.lhs.final_.contains(q) && self.rhs.final_.contains(p) {
			self.final_.insert(result);
		}
		result
	}

	fn pending(&mut self, q: State, p: State, interval: Interval) -> State {
		if let Some(&state) = self.pending.get(&(q, p, interval.lo, interval.hi)) {
			return state;
		}
		let state = self.state_for(Kind::Pending, q, p, interval);
		self.pending.insert((q, p, interval.lo, interval.hi), state);
		state
	}

	fn add(&mut self, source: State, label: Interval, target: State) {
		self.posts[source as usize].push((label, target));
	}

	fn lhs_virtual_target(&self, mid: State) -> State {
		if mid >= 2 * self.num_lhs_states {
			mid - 2 * self.num_lhs_states
		} else {
			mid - self.num_lhs_states
		}
	}

	fn lhs_second(&self, mid: State) -> Vec<(Interval, State)> {
		if mid >= self.num_lhs_states {
			return vec![(Interval::singleton(EPSILON), self.lhs_virtual_target(mid))];
		}
		edges(self.lhs, mid)
	}

	fn rhs_second(&self, mid: State) -> Vec<(Interval, State)> {
		if mid >= self.num_rhs_states {
			return vec![(Interval::singleton(EPSILON), mid - self.num_rhs_states)];
		}
		edges(self.rhs, mid)
	}

	fn expand(&mut self, source: State) {
		let node = self.nodes[source as usize];
		match node.kind {
			Kind::Top => {
				if self.shape == Shape::Chain {
					self.expand_chain_top(source, node.first, node.second);
				} else {
					self.expand_parallel_top(source, node.first, node.second);
				}
			}
			Kind::LhsMid => self.expand_lhs_mid(source, node.first, node.second),
			Kind::RhsMid => {
				for (label, target) in self.rhs_second(node.second) {
					let top = self.top(node.first, target);
					self.add(source, label, top);
				}
			}
			Kind::BothMid => {
				for (label, target) in self.lhs_second(node.first) {
					let target_state = self.state(Kind::RhsMid, target, node.second);
					self.add(source, label, target_state);
				}
			}
			Kind::Pending => {
				let target = self.top(node.first, node.second);
				self.add(source, node.pending, target);
			}
		}
	}

	fn expand_chain_top(&mut self, source: State, q: State, p: State) {
		let lhs_post = self.lhs.delta.state_post(q).clone();
		let rhs_post = self.rhs.delta.state_post(p).clone();
		for entry in lhs_post.entries() {
			for &target in &entry.targets {
				if level_of(self.lhs, target) == 1 {
					let target_state = self.state(Kind::LhsMid, target, p);
					self.add(source, entry.interval, target_state);
				} else if entry.interval.is_epsilon() {
					let target_state =
						self.state(Kind::LhsMid, 2 * self.num_lhs_states + target, p);
					self.add(source, entry.interval, target_state);
				} else {
					for_each_overlap(entry.interval, &rhs_post, |overlap, rhs_entry| {
						for &rhs_target in &rhs_entry.targets {
							let target_state =
								if self.rhs_free && level_of(self.rhs, rhs_target) == 1 {
									self.state(Kind::RhsMid, target, rhs_target)
								} else {
									self.top(target, rhs_target)
								};
							self.add(source, overlap, target_state);
						}
					});
				}
			}
		}
		if rhs_post.find(EPSILON).is_some() {
			let target = self.state(Kind::LhsMid, self.num_lhs_states + q, p);
			self.add(source, Interval::singleton(EPSILON), target);
		}
	}

	fn expand_lhs_mid(&mut self, source: State, mid: State, p: State) {
		let rhs_post = self.rhs.delta.state_post(p).clone();
		if mid < self.num_lhs_states {
			let lhs_post = self.lhs.delta.state_post(mid).clone();
			for_each_overlap_post(&lhs_post, &rhs_post, |overlap, lhs_entry, rhs_entry| {
				for &lhs_target in &lhs_entry.targets {
					for &rhs_target in &rhs_entry.targets {
						self.synchronize_chain_mid(
							source, overlap, lhs_target, rhs_target, rhs_target,
						);
					}
				}
			});
		} else if let Some(rhs_targets) = rhs_post.find(EPSILON) {
			let rhs_targets = rhs_targets.clone();
			for &rhs_target in &rhs_targets {
				let lhs_target = self.lhs_virtual_target(mid);
				self.synchronize_chain_mid(
					source,
					Interval::singleton(EPSILON),
					lhs_target,
					rhs_target,
					rhs_target,
				);
			}
		}
		if mid < self.num_lhs_states {
			if let Some(lhs_targets) = self.lhs.delta.state_post(mid).find(EPSILON) {
				let lhs_targets = lhs_targets.clone();
				for &lhs_target in &lhs_targets {
					self.idle_rhs(source, lhs_target, p);
				}
			}
		} else if mid >= 2 * self.num_lhs_states {
			let lhs_target = self.lhs_virtual_target(mid);
			self.idle_rhs(source, lhs_target, p);
		}
	}

	fn synchronize_chain_mid(
		&mut self,
		source: State,
		overlap: Interval,
		lhs_target: State,
		rhs_target: State,
		rhs_mid: State,
	) {
		if !self.rhs_free {
			let target = self.top(lhs_target, rhs_target);
			self.add(source, overlap, target);
		} else if level_of(self.rhs, rhs_mid) == 1 {
			if self.project_out {
				for (label, target) in self.rhs_second(rhs_mid) {
					let top = self.top(lhs_target, target);
					self.add(source, label, top);
				}
			} else {
				let target = self.state(Kind::RhsMid, lhs_target, rhs_target);
				self.add(source, overlap, target);
			}
		} else if overlap.is_epsilon() && !self.project_out {
			let target = self.state(Kind::RhsMid, lhs_target, self.num_rhs_states + rhs_target);
			self.add(source, overlap, target);
		} else {
			let target = self.top(lhs_target, rhs_target);
			self.add(source, overlap, target);
		}
	}

	fn idle_rhs(&mut self, source: State, lhs_target: State, p: State) {
		if self.rhs_free && !self.project_out {
			let target = self.state(Kind::RhsMid, lhs_target, self.num_rhs_states + p);
			self.add(source, Interval::singleton(EPSILON), target);
		} else {
			let target = self.top(lhs_target, p);
			self.add(source, Interval::singleton(EPSILON), target);
		}
	}

	fn lhs_after(&self, overlap: Interval, target: State) -> (After, State) {
		if !self.lhs_free {
			return (After::Done, target);
		}
		if level_of(self.lhs, target) == 1 {
			return (After::Mid, target);
		}
		if overlap.is_epsilon() {
			return (After::Mid, self.num_lhs_states + target);
		}
		(After::Jump, target)
	}

	fn rhs_after(&self, overlap: Interval, target: State) -> (After, State) {
		if level_of(self.rhs, target) == 1 {
			return (After::Mid, target);
		}
		if overlap.is_epsilon() {
			return (After::Mid, self.num_rhs_states + target);
		}
		(After::Jump, target)
	}

	fn expand_parallel_top(&mut self, source: State, q: State, p: State) {
		let lhs_post = self.lhs.delta.state_post(q).clone();
		let rhs_post = self.rhs.delta.state_post(p).clone();
		for_each_overlap_post(&lhs_post, &rhs_post, |overlap, lhs_entry, rhs_entry| {
			for &lhs_target in &lhs_entry.targets {
				for &rhs_target in &rhs_entry.targets {
					let lhs = self.lhs_after(overlap, lhs_target);
					let rhs = self.rhs_after(overlap, rhs_target);
					self.synchronize_parallel(source, overlap, lhs, rhs);
				}
			}
		});
		let epsilon = Interval::singleton(EPSILON);
		if let Some(rhs_targets) = rhs_post.find(EPSILON) {
			let rhs_targets = rhs_targets.clone();
			let idle = if self.lhs_free {
				(After::Mid, self.num_lhs_states + q)
			} else {
				(After::Done, q)
			};
			for &rhs_target in &rhs_targets {
				let rhs = self.rhs_after(epsilon, rhs_target);
				self.synchronize_parallel(source, epsilon, idle, rhs);
			}
		}
		if let Some(lhs_targets) = lhs_post.find(EPSILON) {
			let lhs_targets = lhs_targets.clone();
			for &lhs_target in &lhs_targets {
				let lhs = self.lhs_after(epsilon, lhs_target);
				self.synchronize_parallel(
					source,
					epsilon,
					lhs,
					(After::Mid, self.num_rhs_states + p),
				);
			}
		}
	}

	fn synchronize_parallel(
		&mut self,
		source: State,
		overlap: Interval,
		(lhs_after, lhs_state): (After, State),
		(rhs_after, rhs_state): (After, State),
	) {
		if rhs_after == After::Jump {
			if lhs_after == After::Mid {
				assert!(self.project_out);
				for (label, target) in self.lhs_second(lhs_state) {
					let pending = self.pending(target, rhs_state, overlap);
					self.add(source, label, pending);
				}
			} else {
				let target = self.top(lhs_state, rhs_state);
				self.add(source, overlap, target);
			}
		} else if lhs_after != After::Mid {
			let target = self.state(Kind::RhsMid, lhs_state, rhs_state);
			self.add(source, overlap, target);
		} else if !self.project_out {
			let target = self.state(Kind::BothMid, lhs_state, rhs_state);
			self.add(source, overlap, target);
		} else {
			for (label, target) in self.lhs_second(lhs_state) {
				let target = self.state(Kind::RhsMid, target, rhs_state);
				self.add(source, label, target);
			}
		}
	}
}

fn level_of(aut: &NftIntv, state: State) -> Level {
	aut.levels
		.levels
		.get(state as usize)
		.copied()
		.unwrap_or(DEFAULT_LEVEL)
}

fn edges(aut: &NftIntv, state: State) -> Vec<(Interval, State)> {
	aut.delta
		.state_post(state)
		.entries()
		.iter()
		.flat_map(|entry| entry.targets.iter().map(|&target| (entry.interval, target)))
		.collect()
}

fn for_each_overlap(
	interval: Interval,
	post: &IntervalPost,
	mut on_overlap: impl FnMut(Interval, &IntervalPostEntry),
) {
	let entries = post.entries();
	let mut index = entries.partition_point(|entry| entry.interval.hi < interval.lo);
	while let Some(entry) = entries.get(index) {
		if entry.interval.lo > interval.hi {
			break;
		}
		on_overlap(
			Interval::new(
				interval.lo.max(entry.interval.lo),
				interval.hi.min(entry.interval.hi),
			),
			entry,
		);
		index += 1;
	}
}

fn for_each_overlap_post(
	lhs: &IntervalPost,
	rhs: &IntervalPost,
	mut on_overlap: impl FnMut(Interval, &IntervalPostEntry, &IntervalPostEntry),
) {
	let lhs_entries = lhs.entries();
	let rhs_entries = rhs.entries();
	let (mut lhs_index, mut rhs_index) = (0, 0);
	while let (Some(lhs_entry), Some(rhs_entry)) =
		(lhs_entries.get(lhs_index), rhs_entries.get(rhs_index))
	{
		let lo = lhs_entry.interval.lo.max(rhs_entry.interval.lo);
		let hi = lhs_entry.interval.hi.min(rhs_entry.interval.hi);
		if lo <= hi {
			on_overlap(Interval::new(lo, hi), lhs_entry, rhs_entry);
		}
		if lhs_entry.interval.hi < rhs_entry.interval.hi {
			lhs_index += 1;
		} else {
			rhs_index += 1;
		}
	}
}

fn has_identity_jump_shape(aut: &NftIntv) -> bool {
	let num_levels = aut.levels.num_levels;
	if num_levels != 1 && num_levels != 2 {
		return false;
	}
	for (source, post) in aut.delta.posts().iter().enumerate() {
		let source_level = level_of(aut, source as State);
		if source_level as usize >= num_levels {
			return false;
		}
		for entry in post.entries() {
			if entry.interval.lo >= crate::DONT_CARE && entry.interval.lo != EPSILON {
				return false;
			}
			for &target in &entry.targets {
				let target_level = level_of(aut, target);
				if (num_levels == 1 && target_level != 0)
					|| (num_levels == 2
						&& ((source_level == 0 && target_level > 1)
							|| (source_level == 1 && target_level != 0)))
				{
					return false;
				}
			}
		}
	}
	true
}

fn has_symbol_jump(aut: &NftIntv) -> bool {
	aut.delta.posts().iter().any(|post| {
		post.entries().iter().any(|entry| {
			!entry.interval.is_epsilon()
				&& entry
					.targets
					.iter()
					.any(|&target| level_of(aut, target) == 0)
		})
	})
}

fn check_sync_level(
	caller: &str,
	side: &str,
	aut: &NftIntv,
	level: Level,
) -> Result<(), InvalidComposition> {
	if level as usize >= aut.levels.num_levels {
		return Err(InvalidComposition(format!(
			"{caller}: synchronization level {level} is out of range for the {side} NFT with {} levels.",
			aut.levels.num_levels
		)));
	}
	Ok(())
}

/// Native identity-jump product, or `None` outside its domain.
pub(super) fn compose_identity_jumps(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	normalization: CompositionNormalization,
) -> Result<Option<NftIntv>, InvalidComposition> {
	check_sync_level("compose_identity_jumps", "lhs", lhs, lhs_sync_level)?;
	check_sync_level("compose_identity_jumps", "rhs", rhs, rhs_sync_level)?;
	let removed = if project_out_sync_levels { 2 } else { 1 };
	if lhs.levels.num_levels + rhs.levels.num_levels <= removed {
		return Err(InvalidComposition(format!(
			"compose_identity_jumps: composing {} and {} levels on 1 synchronization level(s){} leaves no levels.",
			lhs.levels.num_levels,
			rhs.levels.num_levels,
			if project_out_sync_levels {
				" projected out"
			} else {
				""
			}
		)));
	}
	if !has_identity_jump_shape(lhs)
		|| !has_identity_jump_shape(rhs)
		|| !(has_symbol_jump(lhs) || has_symbol_jump(rhs))
	{
		return Ok(None);
	}
	let lhs_free = lhs.levels.num_levels == 2;
	let rhs_free = rhs.levels.num_levels == 2;
	let mut first = lhs;
	let mut second = rhs;
	let mut shape = Shape::Chain;
	if lhs_sync_level == 0 && rhs_sync_level == 0 {
		if !lhs_free && !rhs_free {
			return Ok(None);
		}
		shape = Shape::Parallel;
		if !rhs_free {
			std::mem::swap(&mut first, &mut second);
		}
		if !project_out_sync_levels && first.levels.num_levels == 2 && has_symbol_jump(second) {
			return Ok(None);
		}
	} else if rhs_free && rhs_sync_level == 1 && lhs_sync_level == 0 {
		std::mem::swap(&mut first, &mut second);
	} else if !lhs_free || lhs_sync_level != 1 || rhs_sync_level != 0 {
		return Ok(None);
	}
	let one_level_result = project_out_sync_levels && !(lhs_free && rhs_free);
	let mut result = Composer::new(
		first,
		second,
		shape,
		project_out_sync_levels && !one_level_result,
	)
	.run();
	if one_level_result {
		result = projection::project_out(
			&result,
			&[u32::from(shape == Shape::Chain)],
			crate::JumpMode::RepeatSymbol,
		)
		.expect("one level remains after identity composition");
	}
	result = structural::trim(&result);
	if normalization == CompositionNormalization::Full {
		result = reduce::reduce(&result);
	}
	Ok(Some(result))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parallel_identity_keeps_a_wide_jump_correlated() {
		let mut input_aut = crate::NfaIntv::with_states(2);
		input_aut.initial.insert(0);
		input_aut.final_.insert(1);
		input_aut.delta.add(0, Interval::new(1, 1_000_000), 1);
		let input = NftIntv::from_nfa_with_default(input_aut, 1, 0);
		let mut jump = NftIntv::with_states(1, 2);
		jump.initial.insert(0);
		jump.final_.insert(0);
		jump.add_transition(0, Interval::new(1, 1_000_000), 0);
		let result =
			compose_identity_jumps(&input, &jump, 0, 0, false, CompositionNormalization::Trim)
				.unwrap()
				.expect("the parallel identity domain applies");
		assert!(result.delta.num_transitions() < 20);
		assert!(
			crate::ops::nftintv::word::is_in_lang_by_levels(
				&result,
				&[vec![934_800], vec![934_800]],
				false,
				crate::JumpMode::RepeatSymbol,
				true,
			)
			.unwrap()
		);
		assert!(
			!crate::ops::nftintv::word::is_in_lang_by_levels(
				&result,
				&[vec![934_800], vec![934_801]],
				false,
				crate::JumpMode::RepeatSymbol,
				true,
			)
			.unwrap()
		);
	}
}
