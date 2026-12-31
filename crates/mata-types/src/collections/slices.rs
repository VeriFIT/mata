//! Slices that share one vector, sorted into it by counting or one after the other, and a table that numbers different
//! ones.

use std::hash::{BuildHasher, Hash};
use std::mem;
use std::num::NonZero;

use prefetch_index::prefetch_index;
use rustc_hash::FxBuildHasher;

use crate::ids::{Raw, to_index};

/// Slices that lie one after the other in one vector, numbered from 0 on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slices<T> {
    items: Vec<T>,
    /// Slice `i` goes from item `offsets[i]` to item `offsets[i + 1]`.
    offsets: Vec<usize>,
}

impl<T: Copy> Slices<T> {
    #[must_use]
    pub fn new() -> Slices<T> {
        Slices {
            items: Vec::new(),
            offsets: vec![0],
        }
    }

    fn with_capacity(slices: usize, items: usize) -> Slices<T> {
        let mut offsets = Vec::with_capacity(slices + 1);
        offsets.push(0);

        Slices {
            items: Vec::with_capacity(items),
            offsets,
        }
    }

    /// The number of slices.
    #[inline]
    #[must_use]
    pub fn num_slices(&self) -> usize {
        self.offsets.len() - 1
    }

    /// The number of items in all slices.
    #[inline]
    #[must_use]
    pub fn num_items(&self) -> usize {
        self.items.len()
    }

    #[inline]
    #[must_use]
    pub fn get(&self, index: usize) -> &[T] {
        let ends = &self.offsets[index..index + 2];
        &self.items[ends[0]..ends[1]]
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &[T]> + Clone {
        (0..self.num_slices()).map(|index| self.get(index))
    }

    /// Adds a slice with the given items.
    #[inline]
    pub fn push(&mut self, items: impl IntoIterator<Item = T>) {
        self.items.extend(items);
        self.offsets.push(self.items.len());
    }

    /// Makes room for more slices, but not for their items.
    pub fn reserve(&mut self, additional: usize) {
        self.offsets.reserve(additional);
    }

    /// Removes all slices.
    pub fn clear(&mut self) {
        self.items.clear();
        self.offsets.truncate(1);
    }

    /// The items of all slices one after the other, and where each slice ends.
    #[must_use]
    pub fn into_parts(mut self) -> (Vec<T>, Vec<usize>) {
        self.offsets.remove(0);
        (self.items, self.offsets)
    }
}

impl<T: Copy> Default for Slices<T> {
    fn default() -> Slices<T> {
        Self::new()
    }
}

impl<T: Copy, I: IntoIterator<Item = T>> FromIterator<I> for Slices<T> {
    fn from_iter<A: IntoIterator<Item = I>>(all: A) -> Slices<T> {
        let mut slices = Slices::new();

        for items in all {
            slices.push(items);
        }

        slices
    }
}

/// An index below the largest number. It is stored as its successor, so that an optional one takes no more memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmallIndex(NonZero<Raw>);

impl SmallIndex {
    #[inline]
    pub fn new(index: usize) -> SmallIndex {
        let successor = Raw::try_from(index + 1).ok().and_then(NonZero::new);
        SmallIndex(successor.expect("the index is below the largest number of a state"))
    }

    #[inline]
    #[must_use]
    pub fn get(self) -> usize {
        to_index(self.0.get()) - 1
    }
}

/// A slice and its hash, so that most searches read no other slice than the right one.
#[derive(Clone, Copy, Debug)]
struct Place {
    slice: SmallIndex,
    hash: u32,
}

/// Different slices, numbered in the order in which they were added, which are found by their hash.
///
/// Half of the places are free, and a search tries one place after the other. A caller that hashes the slices itself
/// can [`prefetch`](SliceTable::prefetch) the place of one before it searches for it.
#[derive(Clone, Debug)]
pub struct SliceTable<T> {
    slices: Slices<T>,
    /// The number of places is a power of two.
    places: Vec<Option<Place>>,
}

impl<T: Copy + Eq> SliceTable<T> {
    const MIN_PLACES: usize = 64;

    #[must_use]
    pub fn new() -> SliceTable<T> {
        SliceTable {
            slices: Slices::new(),
            places: vec![None; Self::MIN_PLACES],
        }
    }

    /// A table with room for the given numbers of slices and of items in them.
    #[must_use]
    pub fn with_capacity(slices: usize, items: usize) -> SliceTable<T> {
        SliceTable {
            slices: Slices::with_capacity(slices, items),
            places: vec![None; (2 * slices).next_power_of_two().max(Self::MIN_PLACES)],
        }
    }

    /// The number of slices.
    #[inline]
    #[must_use]
    pub fn num_slices(&self) -> usize {
        self.slices.num_slices()
    }

    #[inline]
    #[must_use]
    pub fn get(&self, index: usize) -> &[T] {
        self.slices.get(index)
    }

    #[must_use]
    pub fn slices(&self) -> &Slices<T> {
        &self.slices
    }

    #[must_use]
    pub fn into_slices(self) -> Slices<T> {
        self.slices
    }

    /// The size of the memory in which a search looks for the hash, in bytes.
    #[inline]
    #[must_use]
    pub fn search_bytes(&self) -> usize {
        size_of_val(&*self.places)
    }

    /// Asks the processor to load the place where a search for `hash` starts, where it can do that.
    #[inline]
    pub fn prefetch(&self, hash: u32) {
        // The reads of a large table wait for memory.
        prefetch_index(&self.places, self.home(hash));
    }

    /// The number of the slice with these items, if there is one.
    #[inline]
    pub fn find(&self, items: &[T], hash: u32) -> Option<usize> {
        let mut position = self.home(hash);

        while let Some(place) = self.places[position] {
            if place.hash == hash && self.slices.get(place.slice.get()) == items {
                return Some(place.slice.get());
            }

            position = self.after(position);
        }

        None
    }

    /// Adds a slice that is not in the table yet, and returns its number.
    pub fn insert(&mut self, items: &[T], hash: u32) -> usize {
        debug_assert!(self.find(items, hash).is_none());

        let index = self.num_slices();
        let place = Place {
            slice: SmallIndex::new(index),
            hash,
        };

        self.slices.push(items.iter().copied());

        if 2 * self.num_slices() > self.places.len() {
            self.grow();
        }

        self.put(place);

        index
    }

    /// The number of the slice with these items, which is added if it is new, and whether it is.
    #[inline]
    pub fn find_or_insert(&mut self, items: &[T]) -> (usize, bool)
    where
        T: Hash,
    {
        let hash = (FxBuildHasher.hash_one(items) & 0xffff_ffff) as u32;

        match self.find(items, hash) {
            Some(index) => (index, false),
            None => (self.insert(items, hash), true),
        }
    }

    /// Puts a new slice into the first free place of its search.
    fn put(&mut self, place: Place) {
        let mut position = self.home(place.hash);

        while self.places[position].is_some() {
            position = self.after(position);
        }

        self.places[position] = Some(place);
    }

    #[inline]
    fn home(&self, hash: u32) -> usize {
        hash as usize & (self.places.len() - 1)
    }

    #[inline]
    fn after(&self, position: usize) -> usize {
        (position + 1) & (self.places.len() - 1)
    }

    #[cold]
    fn grow(&mut self) {
        let empty = vec![None; 2 * self.places.len()];

        for place in mem::replace(&mut self.places, empty).into_iter().flatten() {
            self.put(place);
        }
    }
}

impl<T: Copy + Eq> Default for SliceTable<T> {
    fn default() -> SliceTable<T> {
        Self::new()
    }
}

/// The number of items for each bucket, which is all that has to be known before the buckets are filled.
#[derive(Clone, Debug)]
pub struct BucketSizes {
    /// The size of a bucket is at the position after its number.
    sizes: Vec<usize>,
}

impl BucketSizes {
    #[must_use]
    pub fn new(num_buckets: usize) -> BucketSizes {
        BucketSizes {
            sizes: vec![0; num_buckets + 1],
        }
    }

    /// Counts one more item for `bucket`.
    #[inline]
    pub fn count(&mut self, bucket: usize) {
        self.sizes[bucket + 1] += 1;
    }

    /// The buckets with room for the counted items, each of which has to be pushed. Until then its place holds `fill`.
    pub fn into_buckets<T: Clone>(self, fill: T) -> Buckets<T> {
        let mut offsets = self.sizes;
        let mut total = 0;

        for offset in &mut offsets[1..] {
            total += *offset;
            *offset = total - *offset;
        }

        Buckets {
            offsets,
            items: vec![fill; total],
        }
    }
}

/// Items in numbered buckets. The items of a bucket are in the order in which they were pushed.
#[derive(Clone, Debug)]
pub struct Buckets<T> {
    /// Where each bucket ends, at the position after its number, and so where the next one starts. While the buckets
    /// are filled, it is the place for the next item of the bucket.
    offsets: Vec<usize>,
    items: Vec<T>,
}

impl<T: Copy> Buckets<T> {
    /// The items in `num_buckets` buckets, each after the number of its bucket.
    pub fn from_items(
        num_buckets: usize,
        items: impl Iterator<Item = (usize, T)> + Clone,
    ) -> Buckets<T> {
        let mut sizes = BucketSizes::new(num_buckets);
        items.clone().for_each(|(bucket, _)| sizes.count(bucket));

        let Some((_, first)) = items.clone().next() else {
            return Buckets {
                offsets: sizes.sizes,
                items: Vec::new(),
            };
        };

        let mut buckets = sizes.into_buckets(first);
        items.for_each(|(bucket, item)| buckets.push(bucket, item));

        buckets
    }
}

impl<T> Buckets<T> {
    #[inline]
    pub fn push(&mut self, bucket: usize, item: T) {
        let end = &mut self.offsets[bucket + 1];
        self.items[*end] = item;
        *end += 1;
    }

    /// The number of buckets.
    #[must_use]
    pub fn num_buckets(&self) -> usize {
        self.offsets.len() - 1
    }

    #[inline]
    #[must_use]
    pub fn get(&self, bucket: usize) -> &[T] {
        &self.items[self.offsets[bucket]..self.offsets[bucket + 1]]
    }

    #[inline]
    pub fn get_mut(&mut self, bucket: usize) -> &mut [T] {
        &mut self.items[self.offsets[bucket]..self.offsets[bucket + 1]]
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use indexmap::IndexSet;
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn slices() {
        let mut slices = Slices::from_iter([vec![1, 2], vec![], vec![3]]);
        assert_eq!((slices.num_slices(), slices.num_items()), (3, 3));
        assert!(slices.iter().eq([[1, 2].as_slice(), &[], &[3]]));

        assert_eq!(slices.clone().into_parts(), (vec![1, 2, 3], vec![2, 2, 3]));

        slices.clear();
        assert_eq!(slices.num_slices(), 0);
        slices.push([4]);
        assert_eq!(slices.get(0), [4]);
    }

    /// Compares a table with an [`IndexSet`], with its own hashes and with some that many slices have.
    #[test]
    fn random_table() {
        for (seed, num_hashes) in (0..12).zip([None, Some(3), Some(100)].into_iter().cycle()) {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

            let mut table = if seed % 2 == 0 {
                SliceTable::new()
            } else {
                SliceTable::with_capacity(100, 200)
            };

            let mut expected = IndexSet::new();

            for _ in 0..300 {
                let len = rng.random_range(0..5);
                let slice = (0..len)
                    .map(|_| rng.random_range(0..6_u32))
                    .collect::<Vec<_>>();

                let added = if let Some(num_hashes) = num_hashes {
                    let hash = slice.iter().fold(0, |sum, item| 7 * sum + item) % num_hashes;
                    table.prefetch(hash);

                    table.find(&slice, hash).map_or_else(
                        || (table.insert(&slice, hash), true),
                        |index| (index, false),
                    )
                } else {
                    table.find_or_insert(&slice)
                };

                assert_eq!(added, expected.insert_full(slice));
            }

            assert_eq!(table.num_slices(), expected.len());
            assert!(table.slices().iter().eq(expected.iter().map(Vec::as_slice)));
            assert_eq!(table.get(1), expected[1]);
            assert_eq!(table.into_slices().num_slices(), expected.len());
        }
    }

    #[test]
    fn buckets_keep_the_order() {
        let items = [(2, 'c'), (0, 'x'), (2, 'a'), (2, 'b'), (0, 'x')];
        let mut buckets = Buckets::from_items(4, items.into_iter());

        assert_eq!(buckets.num_buckets(), 4);
        assert_eq!(buckets.get(0), ['x', 'x']);
        assert_eq!(buckets.get(1), []);
        assert_eq!(buckets.get(2), ['c', 'a', 'b']);
        assert_eq!(buckets.get(3), []);

        buckets.get_mut(2).sort_unstable();
        assert_eq!(buckets.get(2), ['a', 'b', 'c']);
    }

    #[test]
    fn no_items() {
        let buckets = Buckets::<char>::from_items(2, iter::empty());

        assert_eq!(buckets.num_buckets(), 2);
        assert_eq!(buckets.get(1), []);
    }
}
