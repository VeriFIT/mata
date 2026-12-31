//! A map from pairs of states to states.

use std::num::NonZero;

use rustc_hash::FxHashMap;

use crate::State;

/// The most cells of a matrix.
const MAX_CELLS: usize = 50_000_000;

/// The most cells of a matrix that is not cut into blocks.
const MAX_FLAT_CELLS: usize = 1 << 20;

/// The number of cells in a block.
const BLOCK_LEN: usize = 64;

/// One more than the index of a state, or none. The cells are most of the memory of a product, so they have 32 bits for
/// states of any width.
type Cell = Option<NonZero<u32>>;

/// The state of a product for each pair of states that it has.
///
/// The pairs are the cells of a matrix. Many products have few of the pairs, and these lie close together, so a large
/// matrix is cut into blocks that take memory from their first state on. A small one is faster without blocks.
#[derive(Clone, Debug)]
pub struct PairTable {
    num_columns: u32,
    /// Where each block starts in `cells`, 0 for one without states. A small matrix has no blocks.
    starts: Vec<u32>,
    /// The cells of a small matrix, or an empty block and the blocks with states.
    cells: Vec<Cell>,
    /// The states of the pairs outside of the matrix, which has no cells if it would be too large.
    others: FxHashMap<(State, State), State>,
}

impl PairTable {
    /// An empty table for pairs of a state below `num_rows` and one below `num_columns`.
    #[must_use]
    pub fn new(num_rows: usize, num_columns: usize) -> PairTable {
        let num_cells = num_rows
            .checked_mul(num_columns)
            .filter(|&num_cells| num_cells <= MAX_CELLS)
            .unwrap_or(0);

        // The system gives memory to the empty cells only when they are used.
        let (starts, cells) = if num_cells <= MAX_FLAT_CELLS {
            (Vec::new(), vec![None; num_cells])
        } else {
            let num_blocks = num_cells.div_ceil(BLOCK_LEN);
            (vec![0; num_blocks], empty_block(num_blocks))
        };

        PairTable {
            num_columns: u32::try_from(num_columns).unwrap_or(0),
            starts,
            cells,
            others: FxHashMap::default(),
        }
    }

    /// Where the cell of a pair is in `cells`. For a pair outside of the matrix it is `None` or past the end.
    #[inline]
    fn position(&self, row: State, column: State) -> Option<usize> {
        let num_columns = self.num_columns as usize;

        if column.index() >= num_columns {
            return None;
        }

        let cell = row
            .index()
            .checked_mul(num_columns)?
            .checked_add(column.index())?;

        if self.starts.is_empty() {
            return Some(cell);
        }

        Some(*self.starts.get(cell / BLOCK_LEN)? as usize + cell % BLOCK_LEN)
    }

    /// The cell of a pair in the matrix. Its block gets memory if it has none.
    #[inline]
    fn cell_mut(&mut self, row: State, column: State) -> Option<&mut Cell> {
        let mut position = self.position(row, column)?;

        // All blocks without states share the first one.
        if position < BLOCK_LEN && !self.starts.is_empty() {
            position += self.add_block(row, column);
        }

        self.cells.get_mut(position)
    }

    /// Gives memory to the block of a pair and returns where it starts. It is not inlined, so that the short code for
    /// the other blocks is.
    #[inline(never)]
    fn add_block(&mut self, row: State, column: State) -> usize {
        let cell = row.index() * self.num_columns as usize + column.index();
        let start = self.cells.len();

        self.starts[cell / BLOCK_LEN] =
            u32::try_from(start).expect("a matrix has at most `MAX_CELLS` cells");
        self.cells.resize(start + BLOCK_LEN, None);

        start
    }

    /// The state of a pair, if it has one.
    #[inline]
    #[must_use]
    pub fn get(&self, row: State, column: State) -> Option<State> {
        let position = self.position(row, column);

        if let Some(&cell) = position.and_then(|position| self.cells.get(position)) {
            cell.map(state_in)
        } else {
            self.others.get(&(row, column)).copied()
        }
    }

    /// The state of a pair, which becomes the one that `new` gives if it has none.
    #[inline]
    pub fn get_or_insert_with(
        &mut self,
        row: State,
        column: State,
        new: impl FnOnce() -> State,
    ) -> State {
        let position = self.position(row, column);

        let Some(&cell) = position.and_then(|position| self.cells.get(position)) else {
            return get_or_insert_hashed(&mut self.others, (row, column), new);
        };

        if let Some(number) = cell {
            return state_in(number);
        }

        let state = new();
        self.insert(row, column, state);

        state
    }

    /// Sets the state of a pair.
    #[inline]
    pub fn insert(&mut self, row: State, column: State, state: State) {
        if let Some(cell) = self.cell_mut(row, column) {
            *cell = Some(number_of(state));
        } else {
            insert_hashed(&mut self.others, (row, column), state);
        }
    }
}

/// The cells of an empty block, with room for `num_blocks` more so that they never move.
fn empty_block(num_blocks: usize) -> Vec<Cell> {
    let mut cells = Vec::new();

    // Where the system has less room, the cells grow and move as needed.
    if cells
        .try_reserve_exact((num_blocks + 1) * BLOCK_LEN)
        .is_err()
    {
        cells.reserve(BLOCK_LEN);
    }

    cells.resize(BLOCK_LEN, None);

    cells
}

/// Sets the state of a pair in a hash table. It is not inlined, so that the short code for a matrix is.
#[inline(never)]
fn insert_hashed(
    states: &mut FxHashMap<(State, State), State>,
    pair: (State, State),
    state: State,
) {
    states.insert(pair, state);
}

/// The state of a pair in a hash table, which becomes the one that `new` gives if it has none. It is not inlined
/// either.
#[inline(never)]
fn get_or_insert_hashed(
    states: &mut FxHashMap<(State, State), State>,
    pair: (State, State),
    new: impl FnOnce() -> State,
) -> State {
    *states.entry(pair).or_insert_with(new)
}

#[inline]
fn number_of(state: State) -> NonZero<u32> {
    u32::try_from(state.index())
        .ok()
        .and_then(|index| NonZero::new(index.wrapping_add(1)))
        .expect("a cell has room for all states of a product")
}

#[inline]
fn state_in(number: NonZero<u32>) -> State {
    State::from_index(number.get() as usize - 1)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn cells() {
        for index in [0, 1, u32::MAX as usize - 1] {
            let state = State::from_index(index);
            assert_eq!(state_in(number_of(state)), state);
        }
    }

    #[cfg(feature = "state64")]
    #[test]
    #[should_panic(expected = "a cell has room for all states of a product")]
    fn state_above_a_cell() {
        number_of(State::from_index(u32::MAX as usize));
    }

    #[test]
    fn states_far_outside() {
        let last = State::from_index(u32::MAX as usize - 1);
        let [first, second] = [0, 1].map(State::from);

        for num_states in [10, 2000] {
            let mut table = PairTable::new(num_states, num_states);
            let pairs = [(first, last), (last, first), (last, last)];

            for (row, column) in pairs {
                assert_eq!(table.get(row, column), None);
                table.insert(row, column, second);
                assert_eq!(table.get(row, column), Some(second));
            }

            assert_eq!(table.others.len(), pairs.len());
        }
    }

    #[test]
    fn against_a_tree_map() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        // The matrix of the third table has blocks, that of the fourth one would be too large.
        let sizes = [
            (1, 1),
            (30, 20),
            (1000, 2000),
            (10_000, 10_000),
            (1000, 2000),
        ];
        let mut tables = sizes.map(|(num_rows, num_columns)| PairTable::new(num_rows, num_columns));

        // No system has room for that many blocks, so the cells of the last table grow.
        tables[4].cells = empty_block(usize::MAX / BLOCK_LEN - 1);
        assert!(tables[4].cells.capacity() < tables[2].cells.capacity());

        for ((num_rows, num_columns), mut table) in sizes.into_iter().zip(tables) {
            let mut expected = BTreeMap::new();

            for _ in 0..5000 {
                // Some pairs are outside of the matrix.
                let [row, column] =
                    [(num_rows, 40), (num_columns, 80)].map(|(num_states, most)| {
                        let distance = rng.random_range(0..num_states.min(most) + 3);
                        State::from_index(num_states + 2 - distance)
                    });

                assert_eq!(
                    table.get(row, column),
                    expected.get(&(row, column)).copied()
                );

                let state = State::from_index(expected.len());

                if rng.random_bool(0.5) {
                    table.insert(row, column, state);
                    expected.insert((row, column), state);
                } else {
                    let expected_state = *expected.entry((row, column)).or_insert(state);
                    let found = table.get_or_insert_with(row, column, || state);
                    assert_eq!(found, expected_state);
                }
            }
        }
    }
}
