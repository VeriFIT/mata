//! Simlib's copy-on-write successor counts, with cached rows and singleton rows held in their sum.

use super::{Mask, NONE, SmartSet};

pub(super) struct CounterPool {
	rows: Vec<u32>,
	free: Vec<usize>,
	row_size: usize,
	shift: u32,
}

impl CounterPool {
	pub(super) fn new(states: usize) -> Self {
		let threshold = states.isqrt() >> 1;
		let mut len = 32;
		while len <= threshold {
			len <<= 1;
		}
		let row_size = len - 1;
		Self {
			rows: Vec::new(),
			free: Vec::new(),
			row_size,
			shift: len.trailing_zeros(),
		}
	}

	pub(super) fn row_size(&self) -> usize {
		self.row_size
	}

	pub(super) fn key_of(&self, slot: usize) -> usize {
		((slot / self.row_size) << self.shift) | (slot % self.row_size)
	}

	fn alloc(&mut self) -> usize {
		self.free.pop().unwrap_or_else(|| {
			let index = self.rows.len() / (self.row_size + 1);
			self.rows.resize(self.rows.len() + self.row_size + 1, 0);
			index
		})
	}

	fn row(&self, data: usize) -> &[u32] {
		let start = data * (self.row_size + 1);
		&self.rows[start..=(start + self.row_size)]
	}

	fn row_mut(&mut self, data: usize) -> &mut [u32] {
		let start = data * (self.row_size + 1);
		&mut self.rows[start..=(start + self.row_size)]
	}

	fn reclaim(&mut self, data: usize) {
		self.free.push(data);
	}

	fn release(&mut self, data: usize) {
		let row_size = self.row_size;
		let refs = &mut self.row_mut(data)[row_size];
		*refs -= 1;
		if *refs == 0 {
			self.reclaim(data);
		}
	}
}

#[derive(Clone, Copy)]
struct Row {
	master: usize,
	data: usize,
}

impl Default for Row {
	fn default() -> Self {
		Self {
			master: 0,
			data: NONE,
		}
	}
}

#[derive(Default)]
pub(super) struct SharedCounter {
	rows: Vec<Row>,
}

impl SharedCounter {
	pub(super) fn resize(&mut self, rows: usize) {
		self.rows.resize(rows, Row::default());
	}

	pub(super) fn set(&mut self, pool: &mut CounterPool, key: usize, count: usize) {
		let row_size = pool.row_size;
		let row = &mut self.rows[key >> pool.shift];
		let col = key & row_size;
		if row.master != 0 {
			row.master += count;
			let data = pool.row_mut(row.data);
			data[col] = count as u32;
			data[row_size] = 1;
		} else {
			row.master = count;
			row.data = pool.alloc();
			let data = pool.row_mut(row.data);
			data[row_size] = 0;
			data[col] = count as u32;
		}
	}

	pub(super) fn init(&mut self, pool: &mut CounterPool) {
		for row in &mut self.rows {
			if row.data != NONE && pool.row(row.data)[pool.row_size] != 1 {
				pool.reclaim(row.data);
				row.data = NONE;
			}
		}
	}

	pub(super) fn decr(&mut self, pool: &mut CounterPool, key: usize) -> usize {
		let row_size = pool.row_size;
		// SAFETY: simulation keys and counter rows are built together from the LTS labels and states. An allocated
		// `data` row has `row_size + 1` entries and remains live until released here.
		unsafe {
			let row = self.rows.get_unchecked_mut(key >> pool.shift);
			row.master -= 1;
			if row.data == NONE {
				return row.master;
			}
			let col = key & row_size;
			let mut data = row.data * (row_size + 1);
			let count = *pool.rows.get_unchecked(data + col) as usize;
			if row.master + 1 == count || row.master == 1 {
				pool.release(row.data);
				row.data = NONE;
				return count - 1;
			}
			if *pool.rows.get_unchecked(data + row_size) > 1 {
				*pool.rows.get_unchecked_mut(data + row_size) -= 1;
				let new = pool.alloc();
				let stride = row_size + 1;
				pool.rows.copy_within(data..data + row_size, new * stride);
				data = new * stride;
				*pool.rows.get_unchecked_mut(data + row_size) = 1;
				row.data = new;
			}
			*pool.rows.get_unchecked_mut(data + col) -= 1;
			count - 1
		}
	}

	pub(super) fn copy_labels(
		&self,
		pool: &mut CounterPool,
		labels: &SmartSet,
		label_map: &[(usize, usize)],
	) -> Self {
		let mut sent = 0;
		let mut ranges = Vec::new();
		for label in labels.iter() {
			let (first, end) = label_map[label];
			let end = end.min(self.rows.len());
			if end > first {
				ranges.push(first..end);
				sent = sent.max(end);
			}
		}
		let mut rows = vec![Row::default(); sent];
		let mut seen = Mask::new(sent);
		for range in ranges {
			for i in range {
				if seen.get(i) {
					continue;
				}
				seen.set(i, true);
				let src = self.rows[i];
				if src.data != NONE {
					let row_size = pool.row_size;
					pool.row_mut(src.data)[row_size] += 1;
				}
				rows[i] = src;
			}
		}
		Self { rows }
	}
}
