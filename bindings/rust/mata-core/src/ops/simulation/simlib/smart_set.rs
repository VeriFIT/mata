//! Simlib's insertion-ordered counted set. Each slot indexes the predecessor of its node for constant-time erase.

use super::NONE;

#[derive(Clone, Copy)]
struct Element {
	next: usize,
	key: usize,
	count: usize,
}

pub(super) struct SmartSet {
	first: usize,
	last: usize,
	free: usize,
	len: usize,
	nodes: Vec<Element>,
	// `None` is absent, `Some(NONE)` is the first element.
	index: Vec<Option<usize>>,
}

impl SmartSet {
	pub(super) fn with_range(range: usize) -> Self {
		Self {
			first: NONE,
			last: NONE,
			free: NONE,
			len: 0,
			nodes: Vec::new(),
			index: vec![None; range],
		}
	}

	pub(super) fn len(&self) -> usize {
		self.len
	}

	pub(super) fn contains(&self, key: usize) -> bool {
		self.index[key].is_some()
	}

	pub(super) fn init(&mut self, key: usize, count: usize) {
		if count != 0 {
			*self.insert(key) = count;
		} else if let Some(prev) = self.index[key] {
			self.erase(key, prev);
		}
	}

	pub(super) fn add(&mut self, key: usize) {
		*self.insert(key) += 1;
	}

	fn alloc(&mut self, key: usize) -> usize {
		let element = Element {
			next: NONE,
			key,
			count: 0,
		};
		if self.free == NONE {
			let slot = self.nodes.len();
			self.nodes.push(element);
			slot
		} else {
			let slot = self.free;
			self.free = self.nodes[slot].next;
			self.nodes[slot] = element;
			slot
		}
	}

	fn insert(&mut self, key: usize) -> &mut usize {
		let element = if let Some(prev) = self.index[key] {
			self.next_of(prev)
		} else {
			let element = self.alloc(key);
			self.index[key] = Some(self.last);
			if self.last == NONE {
				self.first = element;
			} else {
				self.nodes[self.last].next = element;
			}
			self.last = element;
			self.len += 1;
			element
		};
		&mut self.nodes[element].count
	}

	fn next_of(&self, prev: usize) -> usize {
		if prev == NONE {
			self.first
		} else {
			self.nodes[prev].next
		}
	}

	fn erase(&mut self, key: usize, prev: usize) {
		let element = self.next_of(prev);
		let next = self.nodes[element].next;
		if prev == NONE {
			self.first = next;
		} else {
			self.nodes[prev].next = next;
		}
		if next == NONE {
			self.last = prev;
		} else {
			self.index[self.nodes[next].key] = Some(prev);
		}
		self.index[key] = None;
		self.nodes[element].next = self.free;
		self.free = element;
		self.len -= 1;
	}

	pub(super) fn remove(&mut self, key: usize) {
		if let Some(prev) = self.index[key] {
			let element = self.next_of(prev);
			if self.nodes[element].count == 1 {
				self.erase(key, prev);
			} else {
				self.nodes[element].count -= 1;
			}
		}
	}

	pub(super) fn assign_flat(&mut self, source: &Self) {
		self.clear();
		self.index.resize(source.index.len(), None);
		for key in source.iter() {
			self.add(key);
		}
	}

	fn clear(&mut self) {
		while self.first != NONE {
			let element = self.first;
			self.first = self.nodes[element].next;
			self.index[self.nodes[element].key] = None;
			self.nodes[element].next = self.free;
			self.free = element;
		}
		self.last = NONE;
		self.len = 0;
	}

	pub(super) fn iter(&self) -> Iter<'_> {
		Iter {
			nodes: &self.nodes,
			next: self.first,
		}
	}
}

impl Default for SmartSet {
	fn default() -> Self {
		Self::with_range(0)
	}
}

pub(super) struct Iter<'a> {
	nodes: &'a [Element],
	next: usize,
}

impl Iterator for Iter<'_> {
	type Item = usize;

	fn next(&mut self) -> Option<usize> {
		let node = *self.nodes.get(self.next)?;
		self.next = node.next;
		Some(node.key)
	}
}
