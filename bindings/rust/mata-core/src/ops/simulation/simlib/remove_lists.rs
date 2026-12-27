//! Simlib's reference-counted lists of pending removals. A writer prepends a fresh segment to a shared list.

use super::NONE;

struct Segment {
	states: Vec<usize>,
	next: usize,
	refs: usize,
}

#[derive(Default)]
pub(super) struct RemoveLists {
	segments: Vec<Segment>,
	free: Vec<usize>,
}

impl RemoveLists {
	pub(super) fn initial(&mut self, states: Vec<usize>) -> usize {
		let slot = self.segments.len();
		self.segments.push(Segment {
			states,
			next: NONE,
			refs: 1,
		});
		slot
	}

	fn alloc(&mut self, next: usize) -> usize {
		if let Some(slot) = self.free.pop() {
			let segment = &mut self.segments[slot];
			segment.states.clear();
			segment.next = next;
			slot
		} else {
			let slot = self.segments.len();
			self.segments.push(Segment {
				states: Vec::new(),
				next,
				refs: 1,
			});
			slot
		}
	}

	pub(super) fn append(&mut self, list: &mut usize, state: usize) -> bool {
		let new = *list == NONE;
		if new || self.segments[*list].refs > 1 {
			*list = self.alloc(*list);
		}
		self.segments[*list].states.push(state);
		new
	}

	pub(super) fn share(&mut self, list: usize) -> usize {
		self.segments[list].refs += 1;
		list
	}

	pub(super) fn release(&mut self, mut list: usize) {
		while list != NONE {
			let segment = &mut self.segments[list];
			if segment.refs > 1 {
				segment.refs -= 1;
				break;
			}
			self.free.push(list);
			list = segment.next;
		}
	}

	pub(super) fn iter(&self, list: usize) -> impl Iterator<Item = usize> + '_ {
		std::iter::successors(self.segments.get(list), |segment| {
			self.segments.get(segment.next)
		})
		.flat_map(|segment| segment.states.iter().copied())
	}
}
