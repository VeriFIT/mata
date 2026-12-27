//! The packed masks and relations of the simulation engine.

use super::super::SimulationRelation;
use super::NONE;

#[derive(Clone, Default)]
pub(super) struct Mask(Vec<u64>);

impl Mask {
	pub(super) fn new(bits: usize) -> Self {
		Self(vec![0; bits.div_ceil(64)])
	}

	pub(super) fn grow(&mut self, bits: usize) {
		let words = bits.div_ceil(64);
		if words > self.0.len() {
			self.0.resize(words, 0);
		}
	}

	pub(super) fn get(&self, bit: usize) -> bool {
		// SAFETY: every caller grows the mask to cover its block/state index before accessing it.
		let word = unsafe { self.0.get_unchecked(bit / 64) };
		word & (1 << (bit % 64)) != 0
	}

	pub(super) fn set(&mut self, bit: usize, value: bool) {
		// SAFETY: every caller grows the mask to cover its block/state index before accessing it.
		let word = unsafe { self.0.get_unchecked_mut(bit / 64) };
		let mask = 1 << (bit % 64);
		if value {
			*word |= mask;
		} else {
			*word &= !mask;
		}
	}
}

#[derive(Clone, Copy)]
pub(super) struct Chunk {
	index: usize,
	bits: u64,
}

type Line = Vec<Chunk>;

/// The cursor is independent of the line borrow: the current pair may be erased between calls to `next`.
#[derive(Default)]
pub(super) struct Cursor {
	pos: usize,
	rest: u64,
}

impl Cursor {
	pub(super) fn next(&mut self, line: &[Chunk]) -> Option<usize> {
		while self.rest == 0 {
			let chunk = line.get(self.pos)?;
			self.rest = chunk.bits;
			self.pos += 1;
		}
		let at = line[self.pos - 1].index * 64 + self.rest.trailing_zeros() as usize;
		self.rest &= self.rest - 1;
		Some(at)
	}
}

pub(super) struct SplittingRelation {
	columns: Vec<Line>,
	rows: Vec<Line>,
	column_sizes: Vec<usize>,
	row_sizes: Vec<usize>,
	size: usize,
}

impl SplittingRelation {
	pub(super) fn new(max_size: usize, index: &[Vec<usize>]) -> Self {
		let mut result = Self {
			columns: vec![Vec::new(); max_size],
			rows: vec![Vec::new(); max_size],
			column_sizes: vec![0; max_size],
			row_sizes: vec![0; max_size],
			size: index.len(),
		};
		for (i, row) in index.iter().enumerate() {
			for &j in row {
				result.set(i, j);
			}
		}
		result
	}

	fn append(line: &mut Line, element: usize) {
		let index = element / 64;
		let bit = 1 << (element % 64);
		if let Some(last) = line.last_mut().filter(|last| last.index == index) {
			last.bits |= bit;
		} else {
			line.push(Chunk { index, bits: bit });
		}
	}

	fn set(&mut self, row: usize, col: usize) {
		Self::append(&mut self.rows[row], col);
		Self::append(&mut self.columns[col], row);
		self.row_sizes[row] += 1;
		self.column_sizes[col] += 1;
	}

	pub(super) fn split(&mut self, index: usize) {
		let new = self.size;
		let mut column = Cursor::default();
		while let Some(row) = column.next(self.column(index)) {
			self.set(row, new);
		}
		let mut row = Cursor::default();
		while let Some(col) = row.next(self.row(index)) {
			if col != new {
				self.set(new, col);
			}
		}
		self.set(new, new);
		self.size += 1;
	}

	pub(super) fn column(&self, i: usize) -> &[Chunk] {
		&self.columns[i]
	}

	pub(super) fn row(&self, i: usize) -> &[Chunk] {
		&self.rows[i]
	}

	pub(super) fn column_size(&self, i: usize) -> usize {
		self.column_sizes[i]
	}

	pub(super) fn row_size(&self, i: usize) -> usize {
		self.row_sizes[i]
	}

	pub(super) fn rows(&self) -> impl Iterator<Item = impl Iterator<Item = usize> + '_> + '_ {
		self.rows[..self.size].iter().map(|line| {
			let mut cursor = Cursor::default();
			std::iter::from_fn(move || cursor.next(line))
		})
	}

	fn remove(line: &mut [Chunk], element: usize) {
		let index = line.partition_point(|chunk| chunk.index < element / 64);
		line[index].bits &= !(1 << (element % 64));
	}

	pub(super) fn erase_row(&mut self, cursor: &Cursor, row: usize, col: usize) {
		self.rows[row][cursor.pos - 1].bits &= !(1 << (col % 64));
		Self::remove(&mut self.columns[col], row);
		self.row_sizes[row] -= 1;
		self.column_sizes[col] -= 1;
	}

	pub(super) fn erase_column(&mut self, cursor: &Cursor, row: usize, col: usize) {
		self.columns[col][cursor.pos - 1].bits &= !(1 << (row % 64));
		Self::remove(&mut self.rows[row], col);
		self.row_sizes[row] -= 1;
		self.column_sizes[col] -= 1;
	}
}

/// `Simlib::Util::BinaryRelation`: a bit per pair of states, with a row width of at least 16 bits.
#[derive(Debug)]
pub struct BinaryRelation {
	words: Vec<u64>,
	row_size: usize,
	size: usize,
}

impl BinaryRelation {
	pub(super) fn new(size: usize) -> Self {
		let row_size = size.max(16);
		Self {
			words: vec![0; (row_size * row_size).div_ceil(64)],
			row_size,
			size,
		}
	}

	pub(super) fn from_bit_rows(size: usize, rows: &[u64]) -> Self {
		let mut result = Self::new(size);
		let source_words = size.div_ceil(64);
		for r in 0..size {
			for (word_index, &source) in rows[r * source_words..(r + 1) * source_words]
				.iter()
				.enumerate()
			{
				let valid = (size - word_index * 64).min(64);
				let word = if valid == 64 {
					source
				} else {
					source & ((1 << valid) - 1)
				};
				let bit = r * result.row_size + word_index * 64;
				let shift = bit % 64;
				result.words[bit / 64] |= word << shift;
				if shift != 0 && valid + shift > 64 {
					result.words[bit / 64 + 1] |= word >> (64 - shift);
				}
			}
		}
		result
	}

	/// The number of states the relation is defined on.
	#[must_use]
	pub fn size(&self) -> usize {
		self.size
	}

	pub(super) fn set(&mut self, r: usize, c: usize) {
		let bit = r * self.row_size + c;
		self.words[bit / 64] |= 1 << (bit % 64);
	}

	pub(super) fn build_index(&self) -> Vec<Vec<usize>> {
		(0..self.size)
			.map(|r| (0..self.size).filter(|&c| self.get(r, c)).collect())
			.collect()
	}
}

impl SimulationRelation for BinaryRelation {
	#[inline]
	fn get(&self, p: usize, q: usize) -> bool {
		let bit = p * self.row_size + q;
		(self.words[bit / 64] >> (bit % 64)) & 1 != 0
	}
}

/// `Simlib::Util::PartitionRelation`: the block of each state and the sparse relation on blocks.
#[derive(Debug)]
pub struct PartitionRelation {
	block_of: Vec<usize>,
	row_begin: Vec<usize>,
	columns: Vec<usize>,
}

impl PartitionRelation {
	pub(super) fn new(block_of: Vec<usize>) -> Self {
		Self {
			block_of,
			row_begin: vec![0],
			columns: Vec::new(),
		}
	}

	pub(super) fn add_row(&mut self, row: impl Iterator<Item = usize>) {
		let start = self.columns.len();
		self.columns.extend(row);
		self.columns[start..].sort_unstable();
		self.row_begin.push(self.columns.len());
	}

	/// The blocks the block `block` is related to, sorted.
	#[must_use]
	pub fn row(&self, block: usize) -> &[usize] {
		&self.columns[self.row_begin[block]..self.row_begin[block + 1]]
	}

	fn get_blocks(&self, i: usize, j: usize) -> bool {
		self.row(i).binary_search(&j).is_ok()
	}

	/// Projects each state onto the least mutually simulating state.
	#[must_use]
	pub fn symmetric_quotient_projection(&self) -> Vec<usize> {
		let blocks = self.row_begin.len() - 1;
		let mut least = vec![NONE; blocks];
		for (i, &b) in self.block_of.iter().enumerate().rev() {
			least[b] = i;
		}
		let mut class_least = vec![NONE; blocks];
		for (b, smallest) in class_least.iter_mut().enumerate() {
			for &c in self.row(b) {
				if least[c] < *smallest && self.get_blocks(c, b) {
					*smallest = least[c];
				}
			}
		}
		self.block_of.iter().map(|&b| class_least[b]).collect()
	}

	/// The number of blocks.
	#[must_use]
	pub fn blocks(&self) -> usize {
		self.row_begin.len() - 1
	}

	/// The block of each element.
	#[must_use]
	pub fn block_of(&self) -> &[usize] {
		&self.block_of
	}
}

impl SimulationRelation for PartitionRelation {
	fn get(&self, p: usize, q: usize) -> bool {
		self.get_blocks(self.block_of[p], self.block_of[q])
	}
}
