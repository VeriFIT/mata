use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::ops::reduce::ReductionDirection;
use crate::{Level, SparseSet, State, Symbol, delta::Transition};

use super::segmentation::{SegmentIndex, reached_from};
use super::shuffle::Shuffle;
use super::{
	Noodle, NoodleOrder, NoodleSegment, NoodleWithEpsilonsCounter, SegmentAutomaton, empty_segment,
	renamed_levels,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
	Single,
	Multiple,
}

type SegmentKey = (State, State);

pub(super) struct Part<A> {
	pub(super) segment: Option<NoodleSegment<A>>,
	/// One slot per initial in the raw segment (or one slot for the first segment).
	pub(super) states: Vec<State>,
}

fn make_whole<A: SegmentAutomaton>(mut aut: A, mut levels: Vec<Level>) -> Option<NoodleSegment<A>> {
	if aut.initial().is_empty() {
		return None;
	}
	aut.unify_initial();
	if !levels.is_empty() {
		levels.resize(aut.num_states(), 0);
	}
	let initial = aut.initial().as_slice()[0];
	Some(NoodleSegment::with_levels(aut, initial, levels))
}

pub(super) fn build_part<A: SegmentAutomaton>(
	aut: &A,
	levels: &[Level],
	first: bool,
	last: bool,
	fin: State,
) -> Part<A> {
	let finals = (!last).then(|| [fin].into_iter().collect());
	let (trimmed, to_trimmed) = aut.trim_between(None, finals.as_ref());
	if trimmed.initial().is_empty() {
		return Part {
			segment: None,
			states: vec![State::MAX; if first { 1 } else { aut.initial().len() }],
		};
	}
	let trimmed_levels = renamed_levels(levels, &to_trimmed, trimmed.num_states());
	let (reduced, to_reduced, reduced_levels) =
		trimmed.reduce_segment(&trimmed_levels, ReductionDirection::Forward);
	if first {
		let segment = make_whole(reduced, reduced_levels);
		let initial = segment
			.as_ref()
			.map_or(State::MAX, |segment| segment.initial);
		Part {
			segment,
			states: vec![initial],
		}
	} else {
		let states = aut
			.initial()
			.iter()
			.map(|init| {
				let trimmed = to_trimmed[init as usize];
				to_reduced
					.get(trimmed as usize)
					.copied()
					.unwrap_or(State::MAX)
			})
			.collect();
		let initial = reduced.initial().as_slice()[0];
		Part {
			segment: Some(NoodleSegment::with_levels(reduced, initial, reduced_levels)),
			states,
		}
	}
}

struct Frame {
	depth: usize,
	children: Vec<SegmentKey>,
	next: usize,
}

struct Odometer {
	cursors: Vec<usize>,
	started: bool,
	reverse: bool,
	exhausted: bool,
}

pub(super) struct Enumerator<A> {
	index: SegmentIndex,
	segments: Vec<A>,
	include_empty: bool,
	mode: Mode,
	order: NoodleOrder,
	shuffle: Option<Box<Shuffle>>,
	unused: State,
	levels: Vec<Level>,
	counter_len: usize,
	initial_positions: Vec<usize>,
	parts: HashMap<(usize, State), Part<A>>,
	reached_finals: HashMap<(usize, State), Vec<State>>,
	sizes: HashMap<(*const A, State), usize>,
	is_target: Vec<bool>,
	empty: Option<NoodleSegment<A>>,
	frames: Vec<Frame>,
	odometer: Option<Odometer>,
	single: Option<NoodleWithEpsilonsCounter<A>>,
	at_noodle: bool,
	current: NoodleWithEpsilonsCounter<A>,
	path: Vec<Option<SegmentKey>>,
	omitted: usize,
	seen: HashSet<Vec<SegmentKey>>,
}

impl<A: SegmentAutomaton> Enumerator<A> {
	pub(super) fn new(
		aut: &A,
		epsilons: &BTreeSet<Symbol>,
		include_empty: bool,
		order: NoodleOrder,
		mode: Mode,
		levels: Vec<Level>,
	) -> Self {
		let index = SegmentIndex::new(aut, epsilons);
		let segments = index.split(aut, epsilons);
		let mut this = Self {
			index,
			segments,
			include_empty,
			mode,
			order,
			shuffle: match order {
				NoodleOrder::Random(seed) => Some(Box::new(Shuffle::new(seed))),
				_ => None,
			},
			unused: State::try_from(aut.num_states()).expect("unused state must fit in State"),
			levels,
			counter_len: epsilons.len(),
			initial_positions: Vec::new(),
			parts: HashMap::new(),
			reached_finals: HashMap::new(),
			sizes: HashMap::new(),
			is_target: Vec::new(),
			empty: None,
			frames: Vec::new(),
			odometer: None,
			single: None,
			at_noodle: false,
			current: Vec::new(),
			path: Vec::new(),
			omitted: 0,
			seen: HashSet::new(),
		};
		if this.segments.len() == 1 {
			let (trimmed, renaming) = this.segments[0].trim_between(None, None);
			let levels = renamed_levels(&this.levels, &renaming, trimmed.num_states());
			this.single = make_whole(trimmed, levels)
				.or_else(|| include_empty.then(empty_segment::<A>))
				.map(|segment| vec![(segment, vec![0; epsilons.len()])]);
			return this;
		}
		this.initial_positions.resize(aut.num_states(), 0);
		for segment in &this.segments[1..] {
			for (pos, init) in segment.initial().iter().enumerate() {
				this.initial_positions[init as usize] = pos;
			}
		}
		if mode == Mode::Single && matches!(order, NoodleOrder::Forward | NoodleOrder::Reverse) {
			this.odometer = Some(Odometer {
				cursors: vec![0; this.index.depths.len()],
				started: false,
				reverse: order == NoodleOrder::Reverse,
				exhausted: this.index.depths.iter().any(Vec::is_empty),
			});
		} else {
			this.is_target.resize(aut.num_states(), false);
			let first = &this.segments[0];
			let reached = (!include_empty).then(|| reached_from(first, first.initial()));
			let mut children = first
				.final_()
				.iter()
				.filter(|&fin| reached.as_ref().is_none_or(|reached| reached[fin as usize]))
				.map(|fin| (this.unused, fin))
				.collect::<Vec<_>>();
			this.order_children(0, &mut children);
			this.frames.push(Frame {
				depth: 0,
				children,
				next: 0,
			});
		}
		this
	}

	fn segment(&mut self, depth: usize, (init, fin): SegmentKey) -> Option<NoodleSegment<A>> {
		let part = self.parts.entry((depth, fin)).or_insert_with(|| {
			build_part(
				&self.segments[depth],
				&self.levels,
				depth == 0,
				depth + 1 == self.segments.len(),
				fin,
			)
		});
		let pos = if depth == 0 {
			0
		} else {
			self.initial_positions[init as usize]
		};
		let state = part.states[pos];
		let mut segment = part.segment.clone().filter(|_| state != State::MAX)?;
		segment.initial = state;
		Some(segment)
	}

	fn get_or_empty(&mut self, depth: usize, key: SegmentKey) -> NoodleSegment<A> {
		self.segment(depth, key)
			.unwrap_or_else(|| self.empty.get_or_insert_with(empty_segment::<A>).clone())
	}

	fn order_children(&mut self, depth: usize, children: &mut [SegmentKey]) {
		match self.order {
			NoodleOrder::Forward => {}
			NoodleOrder::Reverse => children.reverse(),
			NoodleOrder::Random(_) => self
				.shuffle
				.as_mut()
				.expect("random order has a generator")
				.shuffle(children),
			NoodleOrder::SmallestFirst | NoodleOrder::LargestFirst => {
				let mut sized = children
					.iter()
					.map(|&key| {
						let segment = self.get_or_empty(depth, key);
						let size = *self
							.sizes
							.entry((Arc::as_ptr(&segment.automaton), segment.initial))
							.or_insert_with(|| {
								let from = [segment.initial].into_iter().collect();
								reached_from(&*segment.automaton, &from)
									.into_iter()
									.filter(|&reached| reached)
									.count()
							});
						(size, key)
					})
					.collect::<Vec<_>>();
				if self.order == NoodleOrder::SmallestFirst {
					sized.sort_by_key(|&(size, _)| size);
				} else {
					sized.sort_by_key(|&(size, _)| Reverse(size));
				}
				for (child, (_, key)) in children.iter_mut().zip(sized) {
					*child = key;
				}
			}
		}
	}

	fn frame(&mut self, depth: usize, prev: State) -> Frame {
		let mut targets = Vec::new();
		for transition in self.index.outgoing(prev) {
			if !std::mem::replace(&mut self.is_target[transition.target as usize], true) {
				targets.push(transition.target);
			}
		}
		let mut children = Vec::new();
		for target in targets {
			self.is_target[target as usize] = false;
			let finals = self
				.reached_finals
				.entry((depth, target))
				.or_insert_with(|| {
					let aut = &self.segments[depth];
					let reachable = (!self.include_empty).then(|| {
						let from: SparseSet = [target].into_iter().collect();
						reached_from(aut, &from)
					});
					let reached =
						|state: State| reachable.as_ref().is_none_or(|set| set[state as usize]);
					if depth + 1 == self.segments.len() {
						if self.include_empty || aut.final_().iter().any(reached) {
							vec![self.unused]
						} else {
							Vec::new()
						}
					} else {
						aut.final_().iter().filter(|&fin| reached(fin)).collect()
					}
				});
			children.extend(finals.iter().map(|&fin| (target, fin)));
		}
		self.order_children(depth, &mut children);
		Frame {
			depth,
			children,
			next: 0,
		}
	}

	fn push_segment(&mut self, depth: usize, key: SegmentKey) {
		let segment = self.get_or_empty(depth, key);
		if self.mode == Mode::Multiple && segment.is_epsilon_only() {
			self.omitted += 1;
			self.path.push(None);
			return;
		}
		let counters = if self.mode == Mode::Single {
			Vec::new()
		} else if depth == 0 {
			vec![0; self.counter_len]
		} else {
			self.index.counters(key.0).unwrap_or_default().to_vec()
		};
		self.path.push(Some(key));
		self.current.push((segment, counters));
	}

	fn pop_segment(&mut self) {
		if self
			.path
			.pop()
			.expect("one segment per visited depth")
			.is_some()
		{
			self.current.pop();
		} else {
			self.omitted -= 1;
		}
	}

	fn chosen_transition(&self, odometer: &Odometer, depth: usize) -> Transition {
		let edges = &self.index.depths[depth];
		let cursor = odometer.cursors[depth];
		edges[if odometer.reverse {
			edges.len() - 1 - cursor
		} else {
			cursor
		}]
	}

	/// The original odometer changes the first delimiter fastest. Walk backwards to prune disconnected suffixes.
	fn advance_odometer(&mut self, odometer: &mut Odometer) -> bool {
		if odometer.exhausted {
			return false;
		}
		let last = self.index.depths.len() - 1;
		let mut depth = last;
		if std::mem::replace(&mut odometer.started, true) {
			depth = 0;
			odometer.cursors[0] += 1;
		}
		loop {
			if odometer.cursors[depth] == self.index.depths[depth].len() {
				if depth == last {
					odometer.exhausted = true;
					return false;
				}
				depth += 1;
				odometer.cursors[depth] += 1;
				continue;
			}
			if !self.include_empty {
				let edge = self.chosen_transition(odometer, depth);
				let fin = if depth == last {
					self.unused
				} else {
					self.chosen_transition(odometer, depth + 1).source
				};
				if self.segment(depth + 1, (edge.target, fin)).is_none()
					|| (depth == 0 && self.segment(0, (self.unused, edge.source)).is_none())
				{
					odometer.cursors[depth] += 1;
					continue;
				}
			}
			if depth == 0 {
				break;
			}
			depth -= 1;
			odometer.cursors[depth] = 0;
		}
		self.current.clear();
		self.path.clear();
		let mut previous = self.unused;
		for depth in 0..=last {
			let edge = self.chosen_transition(odometer, depth);
			self.push_segment(depth, (previous, edge.source));
			previous = edge.target;
		}
		self.push_segment(last + 1, (previous, self.unused));
		true
	}

	fn advance(&mut self) -> bool {
		if let Some(mut odometer) = self.odometer.take() {
			let ready = self.advance_odometer(&mut odometer);
			self.odometer = Some(odometer);
			return ready;
		}
		if std::mem::take(&mut self.at_noodle) {
			self.pop_segment();
		}
		while let Some(frame) = self.frames.last_mut() {
			let Some(&key) = frame.children.get(frame.next) else {
				self.frames.pop();
				if !self.frames.is_empty() {
					self.pop_segment();
				}
				continue;
			};
			frame.next += 1;
			let depth = frame.depth;
			self.push_segment(depth, key);
			if depth + 1 < self.segments.len() {
				let frame = self.frame(depth + 1, key.1);
				self.frames.push(frame);
			} else if self.omitted == 0
				|| self
					.seen
					.insert(self.path.iter().flatten().copied().collect())
			{
				self.at_noodle = true;
				return true;
			} else {
				self.pop_segment();
			}
		}
		false
	}

	pub(super) fn next_segments(&mut self) -> Option<Noodle<A>> {
		if self.segments.len() == 1 {
			return self
				.single
				.take()
				.map(|noodle| noodle.into_iter().map(|(segment, _)| segment).collect());
		}
		self.advance().then(|| {
			self.current
				.iter()
				.map(|(segment, _)| segment.clone())
				.collect()
		})
	}
}

impl<A: SegmentAutomaton> Iterator for Enumerator<A> {
	type Item = NoodleWithEpsilonsCounter<A>;

	fn next(&mut self) -> Option<Self::Item> {
		if self.segments.len() == 1 {
			return self.single.take();
		}
		self.advance().then(|| self.current.clone())
	}
}
