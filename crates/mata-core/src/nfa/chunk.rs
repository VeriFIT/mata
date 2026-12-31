//! Sets of states as the words of a bit vector.

use std::cmp::Ordering;
use std::{iter, mem};

use mata_types::collections::bits::{self, WORD_BITS};

use crate::State;

/// The factor of the hashes of chunks, 2^64 divided by the golden ratio.
pub(super) const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// A word of a bit vector that is not zero. Bit `i` stands for the state `64 * word + i`.
///
/// A set of states is a slice of chunks, sorted by their words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub(super) bits: u64,
    pub(super) word: usize,
}

impl Chunk {
    /// The set with one state.
    #[inline]
    pub(super) fn of(state: usize) -> Chunk {
        Chunk {
            bits: 1 << (state % WORD_BITS),
            word: state / WORD_BITS,
        }
    }

    /// The states of this chunk, in increasing order.
    #[inline]
    pub(super) fn states(self) -> impl Iterator<Item = usize> {
        bits::ones(self.bits).map(move |bit| self.word * WORD_BITS + bit)
    }

    /// The number of states of this chunk.
    #[inline]
    pub(super) fn len(self) -> usize {
        self.bits.count_ones() as usize
    }

    /// The states of this chunk, of which there are at least two, in the lower and the upper half of the smallest
    /// aligned block around them.
    pub(super) fn halves(self) -> [Chunk; 2] {
        let lowest = self.bits.trailing_zeros();
        let highest = self.bits.ilog2();
        let middle = highest & (u32::MAX << (lowest ^ highest).ilog2());
        let lower = self.bits & ((1 << middle) - 1);

        [lower, self.bits ^ lower].map(|bits| Chunk {
            bits,
            word: self.word,
        })
    }

    /// The non-empty parts of this chunk in blocks of `block_size` states, a power of two up to 64.
    #[inline]
    pub(super) fn patterns(self, block_size: u32) -> impl Iterator<Item = Chunk> {
        let block = u64::MAX >> (u64::BITS - block_size);
        let mut rest = self.bits;

        iter::from_fn(move || {
            if rest == 0 {
                return None;
            }

            let start = rest.trailing_zeros() & !(block_size - 1);
            let bits = rest & (block << start);
            rest ^= bits;

            Some(Chunk {
                bits,
                word: self.word,
            })
        })
    }
}

/// Collects chunks in any order.
#[derive(Clone, Debug)]
pub(super) struct Collector {
    words: Vec<u64>,
    /// A bit for each of the `words` that is not zero.
    is_used: Vec<u64>,
}

impl Collector {
    /// A collector for sets of states below `num_states`.
    pub(super) fn new(num_states: usize) -> Collector {
        let num_words = num_states.div_ceil(WORD_BITS);

        Collector {
            words: vec![0; num_words],
            is_used: vec![0; num_words.div_ceil(WORD_BITS)],
        }
    }

    #[inline]
    pub(super) fn add(&mut self, chunk: Chunk) {
        self.words[chunk.word] |= chunk.bits;
        bits::insert(&mut self.is_used, chunk.word);
    }

    /// Visits the union of the chunks, sorted, and removes them.
    #[inline]
    pub(super) fn drain(&mut self, mut visit: impl FnMut(Chunk)) {
        bits::drain(&mut self.is_used, |word| {
            visit(Chunk {
                bits: mem::take(&mut self.words[word]),
                word,
            });
        });
    }
}

/// Adds `state` to the set that starts at `start`. The states come in increasing order.
#[inline]
pub(super) fn push_state(chunks: &mut Vec<Chunk>, start: usize, state: usize) {
    let chunk = Chunk::of(state);

    match chunks[start..].last_mut() {
        Some(last) if last.word == chunk.word => last.bits |= chunk.bits,
        _ => chunks.push(chunk),
    }
}

/// The set with the given states, which are sorted.
pub(super) fn of_sorted(states: &[State]) -> Vec<Chunk> {
    let mut chunks = Vec::new();

    for state in states {
        push_state(&mut chunks, 0, state.index());
    }

    chunks
}

/// Whether all states of the first set are in the second one.
#[inline]
pub(super) fn is_subset(states: &[Chunk], others: &[Chunk]) -> bool {
    let mut others = others.iter();

    states.iter().all(|chunk| {
        others
            .find(|other| other.word >= chunk.word)
            .is_some_and(|other| other.word == chunk.word && chunk.bits & !other.bits == 0)
    })
}

/// Removes the states of `others` from a set.
pub(super) fn remove(states: &mut Vec<Chunk>, others: &[Chunk]) {
    let mut others = others.iter().peekable();

    for chunk in &mut *states {
        while let Some(other) = others.next_if(|other| other.word <= chunk.word) {
            if other.word == chunk.word {
                chunk.bits &= !other.bits;
            }
        }
    }

    states.retain(|chunk| chunk.bits != 0);
}

/// Whether some state of the set has its bit in `bits` set.
#[inline]
pub(super) fn intersects(states: &[Chunk], bits: &[u64]) -> bool {
    states
        .iter()
        .any(|chunk| bits[chunk.word] & chunk.bits != 0)
}

/// The hash of a set of states, which is faster than that of a library for long sets.
#[inline]
pub(super) fn hash(states: &[Chunk]) -> u32 {
    // Two chains of multiplications that do not wait for each other.
    let mut bits = (states.len() as u64).wrapping_mul(GOLDEN);
    let mut words = !GOLDEN;

    for chunk in states {
        bits = (bits.rotate_left(23) ^ chunk.bits).wrapping_mul(GOLDEN);
        words = (words.rotate_left(23) ^ chunk.word as u64).wrapping_mul(GOLDEN);
    }

    // Two more multiplications, after which every upper bit depends on all bits.
    let mut hash = bits ^ words.rotate_left(32);
    hash = (hash ^ hash >> 32).wrapping_mul(GOLDEN);
    hash = (hash ^ hash >> 32).wrapping_mul(GOLDEN);

    (hash >> 32) as u32
}

/// Writes the union of two sets to the start of `union`, which has room for all their chunks, and returns its length.
#[inline]
pub(super) fn unite(mut left: &[Chunk], mut right: &[Chunk], union: &mut [Chunk]) -> usize {
    let mut len = 0;

    while let ([a, rest_of_left @ ..], [b, rest_of_right @ ..]) = (left, right) {
        union[len] = match a.word.cmp(&b.word) {
            Ordering::Less => {
                left = rest_of_left;
                *a
            }
            Ordering::Greater => {
                right = rest_of_right;
                *b
            }
            Ordering::Equal => {
                left = rest_of_left;
                right = rest_of_right;

                Chunk {
                    bits: a.bits | b.bits,
                    word: a.word,
                }
            }
        };

        len += 1;
    }

    let rest = if left.is_empty() { right } else { left };
    union[len..len + rest.len()].copy_from_slice(rest);

    len + rest.len()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    fn chunks(states: &BTreeSet<usize>) -> Vec<Chunk> {
        let mut chunks = Vec::new();

        for &state in states {
            push_state(&mut chunks, 0, state);
        }

        chunks
    }

    fn states(chunks: &[Chunk]) -> BTreeSet<usize> {
        chunks.iter().flat_map(|chunk| chunk.states()).collect()
    }

    fn random_set(rng: &mut Xoshiro256PlusPlus) -> BTreeSet<usize> {
        (0..rng.random_range(0..40))
            .map(|_| rng.random_range(0..9_000))
            .collect()
    }

    #[test]
    fn unions() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        let mut collector = Collector::new(9_000);

        for _ in 0..500 {
            let sets = [0; 2].map(|_| random_set(&mut rng));
            let [left, right] = [0, 1].map(|index| chunks(&sets[index]));
            assert_eq!(states(&left), sets[0]);

            let expected = chunks(&(&sets[0] | &sets[1]));
            let mut union = vec![Chunk::default(); left.len() + right.len()];
            let len = unite(&left, &right, &mut union);
            assert_eq!(union[..len], expected);

            let mut collected = Vec::new();
            right
                .iter()
                .chain(&left)
                .for_each(|&chunk| collector.add(chunk));

            collector.drain(|chunk| collected.push(chunk));
            assert_eq!(collected, expected);
        }
    }

    #[test]
    fn subsets() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);

        for _ in 0..500 {
            let set = random_set(&mut rng);
            let subset = set
                .iter()
                .copied()
                .filter(|_| rng.random())
                .collect::<BTreeSet<_>>();

            // These have other states in the same words, or states in other words.
            let neighbours = set.iter().map(|state| state ^ 1).collect::<BTreeSet<_>>();

            for other in [subset, neighbours, random_set(&mut rng)] {
                let is_included = is_subset(&chunks(&other), &chunks(&set));
                assert_eq!(is_included, other.is_subset(&set));

                let mut rest = chunks(&set);
                remove(&mut rest, &chunks(&other));
                assert_eq!(rest, chunks(&(&set - &other)));
            }
        }
    }

    #[test]
    fn patterns() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);

        for _ in 0..500 {
            let chunk = Chunk {
                bits: rng.random::<u64>() & rng.random::<u64>() & rng.random::<u64>() | 1,
                word: 3,
            };

            for block_size in [1, 2, 4, 8, 16, 32, 64] {
                let patterns = chunk.patterns(block_size).collect::<Vec<_>>();
                let blocks = patterns.iter().map(|pattern| {
                    let blocks = pattern
                        .states()
                        .map(|state| state / block_size as usize)
                        .collect::<BTreeSet<_>>();

                    assert_eq!(blocks.len(), 1);

                    blocks
                });

                assert!(blocks.is_sorted_by(|a, b| a < b));
                assert_eq!(states(&patterns), states(&[chunk]));
            }

            if chunk.len() > 1 {
                let [lower, upper] = chunk.halves();
                assert!(lower.len() > 0 && upper.len() > 0);
                assert!(lower.states().max() < upper.states().min());
                assert_eq!(states(&[lower, upper]), states(&[chunk]));
            }
        }
    }

    #[test]
    fn halves_of_blocks() {
        let halves = |bits| Chunk { bits, word: 0 }.halves().map(|half| half.bits);

        assert_eq!(halves(0b11), [0b01, 0b10]);
        assert_eq!(halves(0b0110), [0b0010, 0b0100]);
        assert_eq!(halves(0b1111_0000), [0b0011_0000, 0b1100_0000]);
        assert_eq!(halves(u64::MAX), [u64::MAX >> 32, u64::MAX << 32]);
    }
}
