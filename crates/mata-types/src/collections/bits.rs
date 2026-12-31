//! Rows of bits, for matrices and for code that works on whole words. Other sets of numbers are a `FixedBitSet`.

use std::{iter, mem};

pub const WORD_BITS: usize = u64::BITS as usize;

/// A matrix of bits. The bits of a row past the last column are zero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitMatrix {
    words_per_row: usize,
    words: Vec<u64>,
}

impl BitMatrix {
    /// A matrix of zeros.
    #[must_use]
    pub fn new(rows: usize, columns: usize) -> BitMatrix {
        let words_per_row = columns.div_ceil(WORD_BITS);
        let num_words = rows
            .checked_mul(words_per_row)
            .expect("the bits of a matrix fit into the memory");

        BitMatrix {
            words_per_row,
            words: vec![0; num_words],
        }
    }

    #[must_use]
    pub fn words_per_row(&self) -> usize {
        self.words_per_row
    }

    #[inline]
    #[must_use]
    pub fn row(&self, row: usize) -> &[u64] {
        &self.words[row * self.words_per_row..][..self.words_per_row]
    }

    #[inline]
    pub fn row_mut(&mut self, row: usize) -> &mut [u64] {
        &mut self.words[row * self.words_per_row..][..self.words_per_row]
    }

    /// The words of all rows.
    #[must_use]
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    /// The words of all rows.
    pub fn words_mut(&mut self) -> &mut [u64] {
        &mut self.words
    }

    #[inline]
    #[must_use]
    pub fn get(&self, row: usize, column: usize) -> bool {
        debug_assert!(column < self.words_per_row * WORD_BITS);

        // One word needs one check of its index, a row more.
        let word = self.words[row * self.words_per_row + column / WORD_BITS];

        word >> (column % WORD_BITS) & 1 != 0
    }

    #[inline]
    pub fn insert(&mut self, row: usize, column: usize) -> bool {
        insert(self.row_mut(row), column)
    }
}

/// Whether bit `position` of `row` is set.
#[inline]
#[must_use]
pub fn is_set(row: &[u64], position: usize) -> bool {
    row[position / WORD_BITS] >> (position % WORD_BITS) & 1 != 0
}

/// Sets bit `position` of `row` and says whether it was not set before.
#[inline]
pub fn insert(row: &mut [u64], position: usize) -> bool {
    let word = &mut row[position / WORD_BITS];
    let bit = 1 << (position % WORD_BITS);
    let is_new = *word & bit == 0;
    *word |= bit;

    is_new
}

/// Keeps the bits of `row` that `other` has too.
#[inline]
pub fn intersect(row: &mut [u64], other: &[u64]) {
    row.iter_mut()
        .zip(other)
        .for_each(|(word, &other)| *word &= other);
}

/// Adds the bits of `other` to `row`.
#[inline]
pub fn unite(row: &mut [u64], other: &[u64]) {
    row.iter_mut()
        .zip(other)
        .for_each(|(word, &other)| *word |= other);
}

/// The positions of the set bits of `word`, ascending.
#[inline]
pub fn ones(mut word: u64) -> impl Iterator<Item = usize> {
    iter::from_fn(move || {
        if word == 0 {
            return None;
        }

        let position = word.trailing_zeros() as usize;
        word &= word - 1;

        Some(position)
    })
}

/// The positions of the set bits of `row`, ascending.
#[inline]
pub fn ones_of_row(row: &[u64]) -> impl Iterator<Item = usize> {
    row.iter()
        .enumerate()
        .flat_map(|(index, &word)| ones(word).map(move |bit| index * WORD_BITS + bit))
}

/// Calls `visit` with the positions of the set bits of `row`, ascending, and clears them.
#[inline]
pub fn drain(row: &mut [u64], mut visit: impl FnMut(usize)) {
    for (index, word) in row.iter_mut().enumerate() {
        for bit in ones(mem::take(word)) {
            visit(index * WORD_BITS + bit);
        }
    }
}

/// The bits that the last word of a row uses, which are the lowest `columns % 64` ones, or all of them if that is 0.
#[must_use]
pub fn last_word_mask(columns: usize) -> u64 {
    !0 >> (columns.wrapping_neg() % WORD_BITS)
}
