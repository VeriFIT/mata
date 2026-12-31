//! Partitions of states or transitions that are refined by splitting blocks.

use std::hash::Hash;
use std::mem;
use std::ops::Range;

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;

use crate::ids::{Raw, to_index};
use crate::{State, number};

number! {
    /// A block of a partition.
    pub Block
}

/// Where an item is.
#[derive(Clone, Copy, Debug)]
struct Place {
    block: Block,
    /// The position in the items.
    position: Raw,
}

/// The positions of the items of a block, the marked ones first.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    first: Raw,
    first_unmarked: Raw,
    end: Raw,
}

/// A partition of numbered items that is only ever refined.
//
// The order of the items within a block decides in which order Hopcroft's algorithm finds new blocks.
#[derive(Debug)]
pub struct Partition<T> {
    /// The items, block by block.
    items: Vec<T>,
    places: Vec<Place>,
    blocks: Vec<Bounds>,
}

impl Partition<State> {
    /// The partition into the states with equal keys. The blocks are numbered by their smallest states.
    pub fn from_keys<K: Eq + Hash>(keys: impl IntoIterator<Item = K>) -> Partition<State> {
        let mut blocks: IndexSet<K, FxBuildHasher> = IndexSet::default();
        let block_of: Vec<Block> = keys
            .into_iter()
            .map(|key| Block::from(blocks.insert_full(key).0))
            .collect();

        let states = State::first(block_of.len());

        Partition::new(blocks.len(), block_of, states)
    }
}

impl<T: Copy + Default + Into<usize>> Partition<T> {
    /// The partition with the given block of each item, where no block is empty.
    ///
    /// The items of a block get the order that they have in `items`, which has every item once.
    pub fn new(
        num_blocks: usize,
        block_of: Vec<Block>,
        items: impl Iterator<Item = T>,
    ) -> Partition<T> {
        let mut sizes = vec![0; num_blocks];
        for &block in &block_of {
            sizes[block] += 1;
        }

        let mut end = 0;
        let blocks = sizes
            .into_iter()
            .map(|size| {
                let first = end;
                end = Raw::try_from(to_index(first) + size)
                    .expect("the position of an item fits into the number of a state");

                Bounds {
                    first,
                    first_unmarked: first,
                    end: first,
                }
            })
            .collect();

        let mut partition = Partition {
            items: vec![T::default(); block_of.len()],
            places: block_of
                .into_iter()
                .map(|block| Place { block, position: 0 })
                .collect(),
            blocks,
        };

        for item in items {
            let place = &mut partition.places[item.into()];
            let end = &mut partition.blocks[place.block].end;
            partition.items[to_index(*end)] = item;
            place.position = *end;
            *end += 1;
        }

        partition
    }

    #[must_use]
    pub fn num_blocks(&self) -> usize {
        self.blocks.len()
    }

    pub fn blocks(&self) -> impl Iterator<Item = Block> {
        (0..self.blocks.len()).map(Block::from)
    }

    #[inline]
    pub fn block_of(&self, item: T) -> Block {
        self.places[item.into()].block
    }

    /// The items of `block`.
    #[inline]
    #[must_use]
    pub fn items(&self, block: Block) -> &[T] {
        self.items_at(self.positions(block))
    }

    #[inline]
    #[must_use]
    pub fn has_one_item(&self, block: Block) -> bool {
        let bounds = self.blocks[block];
        bounds.first + 1 == bounds.end
    }

    /// The positions of the items of `block`. The same items stay there when the block is split.
    #[inline]
    #[must_use]
    pub fn positions(&self, block: Block) -> Range<usize> {
        let bounds = self.blocks[block];
        to_index(bounds.first)..to_index(bounds.end)
    }

    #[inline]
    #[must_use]
    pub fn items_at(&self, positions: Range<usize>) -> &[T] {
        &self.items[positions]
    }

    /// Marks `item`, which is not marked yet, and returns whether it is the first marked item of its block.
    #[inline]
    pub fn mark(&mut self, item: T) -> bool {
        let place = &mut self.places[item.into()];
        let bounds = &mut self.blocks[place.block];
        let first_unmarked = bounds.first_unmarked;
        bounds.first_unmarked += 1;

        let position = mem::replace(&mut place.position, first_unmarked);
        let other = mem::replace(&mut self.items[to_index(first_unmarked)], item);
        self.items[to_index(position)] = other;
        self.places[other.into()].position = position;

        first_unmarked == bounds.first
    }

    /// Moves the marked items of `block` into a new block and returns it, or only unmarks them if they are all items
    /// of the block.
    #[inline]
    pub fn split(&mut self, block: Block) -> Option<Block> {
        let bounds = &mut self.blocks[block];
        let first_unmarked = bounds.first_unmarked;
        if first_unmarked == bounds.end {
            bounds.first_unmarked = bounds.first;
            return None;
        }

        let split = Bounds {
            first: bounds.first,
            first_unmarked: bounds.first,
            end: first_unmarked,
        };
        bounds.first = first_unmarked;

        let new = Block::from(self.blocks.len());
        self.blocks.push(split);

        for &item in &self.items[to_index(split.first)..to_index(split.end)] {
            self.places[item.into()].block = new;
        }

        Some(new)
    }

    #[must_use]
    pub fn into_block_of(self) -> Vec<Block> {
        self.places.into_iter().map(|place| place.block).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(partition: &Partition<State>, block: usize) -> Vec<usize> {
        let mut states: Vec<usize> = partition
            .items(Block::from(block))
            .iter()
            .map(|state| state.index())
            .collect();

        states.sort_unstable();

        for &state in &states {
            assert_eq!(
                partition.block_of(State::from_index(state)),
                Block::from(block)
            );
        }

        states
    }

    #[test]
    fn mark_and_split() {
        let [first, second] = [0, 1].map(Block::from);
        let mut partition = Partition::new(
            2,
            vec![first, second, first, second, first],
            (0..5).map(State::from),
        );
        assert_eq!(states(&partition, 0), [0, 2, 4]);
        assert_eq!(states(&partition, 1), [1, 3]);

        let positions = partition.positions(first);
        let marked = [4, 1, 0, 3].map(|state| partition.mark(State::from(state)));
        assert_eq!(marked, [true, true, false, false]);

        // Only the marked states leave the first block, and all states of the second one are marked.
        assert_eq!(partition.split(first), Some(Block::from(2)));
        assert_eq!(partition.split(second), None);
        assert_eq!(partition.num_blocks(), 3);
        assert_eq!(states(&partition, 0), [2]);
        assert_eq!(states(&partition, 1), [1, 3]);
        assert_eq!(states(&partition, 2), [0, 4]);

        let mut kept = partition.items_at(positions).to_vec();
        kept.sort_unstable();
        assert_eq!(kept, [0, 2, 4].map(State::from));

        // The marks are gone.
        assert!(partition.mark(State::from(3)));
        assert_eq!(partition.split(second), Some(Block::from(3)));
        assert_eq!(states(&partition, 3), [3]);
    }

    #[test]
    fn order_of_the_items() {
        let [first, second] = [0, 1].map(Block::from);
        let partition = Partition::new(
            2,
            vec![first, second, first, first, second],
            [3, 4, 0, 1, 2].into_iter().map(State::from),
        );
        assert_eq!(partition.items(first), [3, 0, 2].map(State::from));
        assert_eq!(partition.items(second), [4, 1].map(State::from));
    }
}
