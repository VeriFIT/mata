//! The relation on the blocks during the refinement.

use mata_types::collections::bits::{self, WORD_BITS};
use mata_types::collections::partition::Block;
use mata_types::ids::{Raw, to_index};

/// The word with position `index` of a line.
#[derive(Clone, Copy, Debug)]
struct Chunk {
    index: Raw,
    bits: u64,
}

impl Chunk {
    /// The blocks of the bits `bits` in the position of the chunk.
    fn blocks_of(self, bits: u64) -> impl Iterator<Item = Block> {
        bits::ones(bits).map(move |bit| Block::from(to_index(self.index) * WORD_BITS + bit))
    }
}

/// A set of blocks that is cheap to empty.
#[derive(Debug, Default)]
pub(super) struct BlockSet {
    words: Vec<u64>,
    blocks: Vec<Block>,
}

impl BlockSet {
    #[inline]
    pub(super) fn insert(&mut self, block: Block) {
        let index = block.index() / WORD_BITS;
        if self.words.len() <= index {
            self.words.resize(index + 1, 0);
        }

        let bit = 1 << (block.index() % WORD_BITS);
        if self.words[index] & bit == 0 {
            self.words[index] |= bit;
            self.blocks.push(block);
        }
    }

    pub(super) fn clear(&mut self) {
        for block in self.blocks.drain(..) {
            self.words[block.index() / WORD_BITS] = 0;
        }
    }

    /// The blocks in the order in which they came.
    fn iter(&self) -> impl Iterator<Item = Block> {
        self.blocks.iter().copied()
    }

    /// The word with position `index` of the row of bits of the set.
    fn word(&self, index: usize) -> u64 {
        self.words.get(index).copied().unwrap_or(0)
    }
}

/// A row or a column, by ascending index.
#[derive(Clone, Debug, Default)]
struct Line(Vec<Chunk>);

impl Line {
    /// Adds `block`, which is larger than all blocks of the line.
    fn push(&mut self, block: Block) {
        let index = Raw::try_from(block.index() / WORD_BITS)
            .expect("the number of a block fits into that of a state");

        let bit = 1 << (block.index() % WORD_BITS);

        match self.0.last_mut() {
            Some(last) if last.index == index => last.bits |= bit,
            _ => self.0.push(Chunk { index, bits: bit }),
        }
    }

    /// Removes `block`, which is in the line.
    fn remove(&mut self, block: Block) {
        let position = self
            .0
            .binary_search_by_key(&(block.index() / WORD_BITS), |chunk| to_index(chunk.index))
            .expect("a removed block is in the line");

        self.0[position].bits &= !(1 << (block.index() % WORD_BITS));
    }

    /// Moves the blocks that are also in `set` into `taken`.
    fn take(&mut self, set: &BlockSet, taken: &mut Vec<Block>) {
        for chunk in &mut self.0 {
            let common = chunk.bits & set.word(to_index(chunk.index));
            chunk.bits ^= common;
            taken.extend(chunk.blocks_of(common));
        }
    }

    fn blocks(&self) -> impl Iterator<Item = Block> {
        self.0.iter().flat_map(|chunk| chunk.blocks_of(chunk.bits))
    }

    /// The same line without zero words.
    fn compacted(&self) -> Line {
        Line(
            self.0
                .iter()
                .copied()
                .filter(|chunk| chunk.bits != 0)
                .collect(),
        )
    }
}

/// A related pair of blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pair {
    pub(super) row: Block,
    pub(super) column: Block,
}

/// A relation on blocks as the nonzero words of the rows of bits of both directions.
///
/// It takes about 2 bits per related pair where it is dense and 32 bytes where it is sparse. A new block has the
/// largest number, so words are only ever added at the end of a line. Erasing pairs may leave zero words.
#[derive(Debug, Default)]
pub(super) struct BlockRelation {
    /// The blocks that each block is related to.
    rows: Vec<Line>,
    /// The blocks that are related to each block.
    columns: Vec<Line>,
}

impl BlockRelation {
    /// Adds the next block as a row that is related to `columns`, which are ascending. The columns take effect once
    /// all rows are there.
    pub(super) fn push_row(&mut self, columns: impl Iterator<Item = Block>) {
        let row = Block::from(self.rows.len());
        let mut line = Line::default();

        for column in columns {
            if self.columns.len() <= column.index() {
                self.columns.resize(column.index() + 1, Line::default());
            }

            self.columns[column].push(row);
            line.push(column);
        }

        self.rows.push(line);
    }

    /// The blocks that `block` is related to, ascending.
    pub(super) fn row(&self, block: Block) -> impl Iterator<Item = Block> {
        self.rows[block].blocks()
    }

    pub(super) fn into_rows(self) -> impl Iterator<Item = Vec<Block>> {
        self.rows.into_iter().map(|line| line.blocks().collect())
    }

    /// Adds the next block, related as `block` is, to `block` and to itself.
    pub(super) fn split(&mut self, block: Block) {
        let new = Block::from(self.rows.len());

        // `block` is related to itself, so its row gets the new block before it is copied, as does the new column.
        for row in self.columns[block].blocks() {
            self.rows[row].push(new);
        }

        self.columns.push(self.columns[block].compacted());

        for column in self.rows[block].blocks() {
            self.columns[column].push(new);
        }

        self.rows.push(self.rows[block].compacted());
    }

    /// Erases the pairs with a row in `rows` and a column in `columns`, and puts them into `erased`, row by row.
    pub(super) fn erase(
        &mut self,
        rows: &BlockSet,
        columns: &BlockSet,
        erased: &mut Vec<Pair>,
        taken: &mut Vec<Block>,
    ) {
        let rows_len: usize = rows.iter().map(|row| self.rows[row].0.len()).sum();
        let columns_len: usize = columns
            .iter()
            .map(|column| self.columns[column].0.len())
            .sum();

        if columns_len < rows_len {
            for column in columns.iter() {
                self.columns[column].take(rows, taken);
                for row in taken.drain(..) {
                    self.rows[row].remove(column);
                    erased.push(Pair { row, column });
                }
            }

            erased.sort_unstable();
        } else {
            for row in rows.iter() {
                self.rows[row].take(columns, taken);
                for column in taken.drain(..) {
                    self.columns[column].remove(row);
                    erased.push(Pair { row, column });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// A relation and the same one as a matrix.
    struct Checked {
        relation: BlockRelation,
        expected: Vec<Vec<bool>>,
    }

    impl Checked {
        fn new(rows: &[&[usize]]) -> Checked {
            let mut relation = BlockRelation::default();
            for row in rows {
                relation.push_row(row.iter().copied().map(Block::from));
            }

            let expected = rows
                .iter()
                .map(|row| {
                    (0..rows.len())
                        .map(|column| row.contains(&column))
                        .collect()
                })
                .collect();

            Checked { relation, expected }
        }

        fn len(&self) -> usize {
            self.expected.len()
        }

        fn check(&self) {
            let blocks = |is_related: &dyn Fn(usize) -> bool| -> Vec<Block> {
                (0..self.len())
                    .filter(|&block| is_related(block))
                    .map(Block::from)
                    .collect()
            };

            for index in 0..self.len() {
                let block = Block::from(index);
                let row: Vec<Block> = self.relation.row(block).collect();
                let column: Vec<Block> = self.relation.columns[block].blocks().collect();
                assert_eq!(row, blocks(&|other| self.expected[index][other]));
                assert_eq!(column, blocks(&|other| self.expected[other][index]));
            }
        }

        fn split(&mut self, block: usize) {
            self.relation.split(Block::from(block));
            for row in &mut self.expected {
                row.push(row[block]);
            }

            let mut row = self.expected[block].clone();
            row[self.expected.len()] = true;
            self.expected.push(row);
            self.check();
        }

        /// Erases the pairs of different blocks in `rows` and `columns`, which have none in common.
        fn erase(&mut self, rows: &[usize], columns: &[usize]) {
            let set = |blocks: &[usize]| {
                let mut set = BlockSet::default();
                blocks
                    .iter()
                    .copied()
                    .map(Block::from)
                    .for_each(|block| set.insert(block));

                set
            };
            let mut erased = Vec::new();
            self.relation
                .erase(&set(rows), &set(columns), &mut erased, &mut Vec::new());

            let mut expected = Vec::new();

            for (row, related) in self.expected.iter_mut().enumerate() {
                for (column, is_related) in related.iter_mut().enumerate() {
                    if rows.contains(&row) && columns.contains(&column) && *is_related {
                        *is_related = false;
                        expected.push(Pair {
                            row: Block::from(row),
                            column: Block::from(column),
                        });
                    }
                }
            }

            erased.sort_unstable();
            assert_eq!(erased, expected);
            self.check();
        }
    }

    #[test]
    fn splits_and_erasures_across_words() {
        let mut relation = Checked::new(&[&[0, 1, 2], &[1], &[0, 2]]);
        relation.check();

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(10);

        while relation.len() < 140 {
            relation.split(rng.random_range(0..relation.len()));

            if relation.len().is_multiple_of(5) {
                let border = rng.random_range(0..=relation.len());
                let rows: Vec<usize> = (0..border).filter(|_| rng.random_ratio(1, 3)).collect();
                let columns: Vec<usize> = (border..relation.len())
                    .filter(|_| rng.random_ratio(1, 3))
                    .collect();

                if rng.random_ratio(1, 2) {
                    relation.erase(&rows, &columns);
                } else {
                    relation.erase(&columns, &rows);
                }
            }
        }

        // The first row and the first column lose their second word, and later splits add to them past it.
        let second_word: Vec<usize> = (64..128).collect();
        relation.erase(&[0], &second_word);
        relation.erase(&second_word, &[0]);
        for block in [63, 64, 127, 128, 0, 100, 0] {
            relation.split(block);
        }

        // All words but the ones on the diagonal become zero.
        for block in 0..relation.len() {
            let others: Vec<usize> = (0..relation.len())
                .filter(|&other| other != block)
                .collect();

            relation.erase(&[block], &others);
        }

        relation.split(130);
    }

    #[test]
    fn cleared_set() {
        let mut set = BlockSet::default();
        for block in [3, 70, 3, 64] {
            set.insert(Block::from(block));
        }

        assert_eq!(set.iter().collect::<Vec<_>>(), [3, 70, 64].map(Block::from));
        assert_eq!(
            [0, 1, 2].map(|word| set.word(word)),
            [1 << 3, 1 | 1 << 6, 0]
        );

        set.clear();
        assert_eq!(set.iter().count(), 0);
        assert_eq!([0, 1].map(|word| set.word(word)), [0, 0]);
    }
}
