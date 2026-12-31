//! The counters of the refinement.
//!
//! For every block, label and state with a transition under the label, the refinement counts the transitions of the
//! state under the label to the blocks related to the block. Most counters of a block equal those of the block that it
//! was split from, so they are kept in short rows that blocks share until one of them changes its row.
//!
//! All rows are in one vector, since an allocation for each row is slower.

use std::num::NonZero;

use mata_types::ids::{Raw, to_index};

/// The number of a row in [`CounterRows`].
type RowId = NonZero<Raw>;

/// The counters of one row, or their sum alone if at most one of them is not zero.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Row {
    sum: Raw,
    counters: Option<RowId>,
}

/// The place of a counter among those of its label, as the number of its row and its position in the row.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slot(Raw);

/// The rows of counters of all blocks.
#[derive(Debug)]
pub(super) struct CounterRows {
    /// Rows of `2^shift` words. The last word of a row is the number of blocks that share it, the others are counters.
    /// The first row is not used.
    words: Vec<Raw>,
    /// The rows that no block uses.
    free: Vec<RowId>,
    shift: u32,
    /// One less than the words of a row, so also the bits of a position in one.
    counters_per_row: usize,
}

impl CounterRows {
    /// Rows for the counters of a system. A block has a row per `r` counters and copies `r` counters to change one, so
    /// `r` grows with the square root of the number of states.
    pub(super) fn new(num_states: usize) -> CounterRows {
        let shift = (num_states.isqrt() / 2).max(16).ilog2() + 1;

        CounterRows {
            words: vec![0; 1 << shift],
            free: Vec::new(),
            shift,
            counters_per_row: (1 << shift) - 1,
        }
    }

    /// The place of the counter with number `index` of a label.
    pub(super) fn slot(&self, index: usize) -> Slot {
        let row = index / self.counters_per_row;
        let position = index % self.counters_per_row;

        Slot(
            Raw::try_from(row << self.shift | position)
                .expect("the place of a counter fits into the number of a state"),
        )
    }

    /// The number of the row of a counter among those of its label.
    #[inline]
    pub(super) fn row_of(&self, slot: Slot) -> usize {
        to_index(slot.0) >> self.shift
    }

    /// The position of a counter in its row.
    #[inline]
    fn position_of(&self, slot: Slot) -> usize {
        to_index(slot.0) & self.counters_per_row
    }

    /// Puts `counters` into new rows of one block.
    pub(super) fn add_rows(&mut self, counters: &[Raw]) -> impl Iterator<Item = Row> {
        counters.chunks(self.counters_per_row).map(|counters| {
            let needs_row = counters
                .iter()
                .filter(|&&counter| counter != 0)
                .nth(1)
                .is_some();

            Row {
                sum: counters.iter().sum(),
                counters: needs_row.then(|| {
                    let row = self.allocate();
                    let start = self.start(row);
                    let end = start + self.counters_per_row;
                    let (used, unused) = self.words[start..end].split_at_mut(counters.len());
                    used.copy_from_slice(counters);
                    unused.fill(0);
                    *self.sharing(row) = 1;

                    row
                }),
            }
        })
    }

    /// Shares `row` with one more block.
    pub(super) fn share(&mut self, row: Row) -> Row {
        if let Some(counters) = row.counters {
            *self.sharing(counters) += 1;
        }

        row
    }

    /// Takes one off the counter in `slot` of `row`, which is not zero, and returns whether it becomes zero.
    #[inline]
    pub(super) fn decrement(&mut self, row: &mut Row, slot: Slot) -> bool {
        row.sum -= 1;
        let Some(counters) = row.counters else {
            return row.sum == 0;
        };

        let start = self.start(counters);
        let position = self.position_of(slot);
        let words = &mut self.words[start..][..=self.counters_per_row];
        let counter = words[position] - 1;

        if row.sum == counter || row.sum == 1 {
            row.counters = None;
            self.release(counters);
        } else if words[self.counters_per_row] == 1 {
            words[position] = counter;
        } else {
            let own = self.unshare(counters);
            row.counters = Some(own);
            let start = self.start(own);
            self.words[start + position] = counter;
        }

        counter == 0
    }

    /// A copy of `row`, which other blocks share.
    ///
    /// It is not inlined, as the loop around `decrement` needs most registers, like `release`.
    #[inline(never)]
    fn unshare(&mut self, row: RowId) -> RowId {
        *self.sharing(row) -= 1;
        let copy = self.allocate();
        let start = self.start(row);
        let end = start + self.counters_per_row;
        let copy_start = self.start(copy);
        self.words.copy_within(start..end, copy_start);
        *self.sharing(copy) = 1;

        copy
    }

    /// Ends the use of `row` by one block.
    #[inline(never)]
    fn release(&mut self, row: RowId) {
        let sharing = self.sharing(row);
        *sharing -= 1;
        if *sharing == 0 {
            self.free.push(row);
        }
    }

    fn allocate(&mut self) -> RowId {
        self.free.pop().unwrap_or_else(|| {
            let index = Raw::try_from(self.words.len() >> self.shift)
                .ok()
                .and_then(RowId::new);

            self.words.resize(self.words.len() + (1 << self.shift), 0);

            index.expect(
                "the first row is not used and the number of a row fits into that of a state",
            )
        })
    }

    #[inline]
    fn start(&self, row: RowId) -> usize {
        to_index(row.get()) << self.shift
    }

    /// The number of blocks that share `row`.
    #[inline]
    fn sharing(&mut self, row: RowId) -> &mut Raw {
        let last = self.start(row) + self.counters_per_row;
        &mut self.words[last]
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// The counters of two blocks that share rows.
    #[test]
    fn random_decrements() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(11);
        let mut counters = CounterRows::new(100);

        for _ in 0..50 {
            let len = rng.random_range(1..=100);
            let density = rng.random_range(0.0..1.0);
            let first: Vec<Raw> = (0..len)
                .map(|_| {
                    if rng.random_bool(density) {
                        rng.random_range(1..=4)
                    } else {
                        0
                    }
                })
                .collect();

            let first_rows: Vec<Row> = counters.add_rows(&first).collect();
            let second_rows: Vec<Row> = first_rows.iter().map(|&row| counters.share(row)).collect();
            let mut blocks = [(first.clone(), first_rows), (first, second_rows)];

            loop {
                let left: Vec<(usize, usize)> = (0..2)
                    .flat_map(|block| (0..len).map(move |index| (block, index)))
                    .filter(|&(block, index)| blocks[block].0[index] != 0)
                    .collect();

                if left.is_empty() {
                    break;
                }

                let (block, index) = left[rng.random_range(0..left.len())];
                let (expected, rows) = &mut blocks[block];
                expected[index] -= 1;
                let slot = counters.slot(index);
                let row = &mut rows[counters.row_of(slot)];
                assert_eq!(counters.decrement(row, slot), expected[index] == 0);
            }

            // A block gives up a row once a single counter of it is left.
            assert!(
                blocks
                    .iter()
                    .flat_map(|(_, rows)| rows)
                    .all(|row| row.counters.is_none())
            );
            assert_eq!(
                counters.free.len() + 1,
                counters.words.len() >> counters.shift
            );
        }
    }

    #[test]
    fn slots() {
        for num_states in [0, 100, 5000, 4_000_000] {
            let counters = CounterRows::new(num_states);
            let indices = (0..5000).collect::<Vec<_>>();

            for (row, indices) in indices.chunks(counters.counters_per_row).enumerate() {
                for (position, &index) in indices.iter().enumerate() {
                    let slot = counters.slot(index);
                    assert_eq!(counters.row_of(slot), row);
                    assert_eq!(counters.position_of(slot), position);
                }
            }
        }
    }
}
