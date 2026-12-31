//! Numbers for the positions of a transducer in its words, and the set of those that a search has reached.
//!
//! With a single word, the position is the number. With several ones, the positions are the digits of the number,
//! unless this gets too large. Then a place gets the next number when the search first reaches it.

use std::hash::BuildHasher;
use std::mem;
use std::ops::Range;

use fixedbitset::FixedBitSet;
use hashbrown::HashTable;
use hashbrown::hash_table::Entry;
use mata_types::number;
use rustc_hash::{FxBuildHasher, FxHashSet};

use crate::State;

number! {
    /// The positions in all words together, where 0 is the start of each of them.
    pub(super) Place
}

/// The number of a word among those that a search reads. They are in the order of their levels.
pub(super) type WordIndex = usize;

/// The places that a search can reach.
pub(super) trait PlaceNumbers {
    /// The positions in all words.
    type Positions: AsRef<[usize]> + Default;

    /// The end of every word.
    fn end(&self) -> Place;

    /// The number of all places, if they are numbered from the outset.
    fn count(&self) -> Option<usize>;

    /// The place with these positions.
    fn find(&mut self, positions: impl Iterator<Item = usize>) -> Place;

    /// Replaces `positions` by those at `place`.
    fn write_positions(&self, place: Place, positions: &mut Self::Positions);

    /// The place after one more symbol in each of the words `read`, where `positions` are those at `place`.
    fn advance(&mut self, place: Place, positions: &[usize], read: Range<WordIndex>) -> Place;
}

/// The places in a single word.
#[derive(Debug)]
pub(super) struct WordPlaces {
    len: usize,
}

impl WordPlaces {
    /// The places in a word of `len` symbols, unless there are too many of them.
    pub(super) fn new(len: usize) -> Option<WordPlaces> {
        u32::try_from(len).is_ok().then_some(WordPlaces { len })
    }
}

impl PlaceNumbers for WordPlaces {
    type Positions = [usize; 1];

    fn end(&self) -> Place {
        Place::from(self.len)
    }

    fn count(&self) -> Option<usize> {
        Some(self.len + 1)
    }

    fn find(&mut self, positions: impl Iterator<Item = usize>) -> Place {
        Place::from(positions.sum::<usize>())
    }

    #[inline]
    fn write_positions(&self, place: Place, positions: &mut [usize; 1]) {
        *positions = [place.index()];
    }

    #[inline]
    fn advance(&mut self, place: Place, _: &[usize], read: Range<WordIndex>) -> Place {
        Place::from(place.index() + read.len())
    }
}

/// Places whose numbers are computed from the positions, which are the digits of the number.
#[derive(Debug)]
pub(super) struct RankedPlaces {
    /// For each word, the number of positions in it.
    radices: Vec<usize>,
    /// For each word, the difference that one step in it makes.
    strides: Vec<usize>,
    count: usize,
}

impl RankedPlaces {
    /// The places in words of the lengths `lens`, unless there are too many of them.
    pub(super) fn new(lens: impl ExactSizeIterator<Item = usize>) -> Option<RankedPlaces> {
        let mut places = RankedPlaces {
            radices: Vec::with_capacity(lens.len()),
            strides: Vec::with_capacity(lens.len()),
            count: 1,
        };

        for len in lens {
            let radix = len + 1;
            places.radices.push(radix);
            places.strides.push(places.count);

            places.count = places
                .count
                .checked_mul(radix)
                .filter(|&count| u32::try_from(count).is_ok())?;
        }

        Some(places)
    }
}

impl PlaceNumbers for RankedPlaces {
    type Positions = Vec<usize>;

    fn end(&self) -> Place {
        Place::from(self.count - 1)
    }

    fn count(&self) -> Option<usize> {
        Some(self.count)
    }

    fn find(&mut self, positions: impl Iterator<Item = usize>) -> Place {
        let place = positions
            .zip(&self.strides)
            .map(|(position, stride)| position * stride)
            .sum::<usize>();

        Place::from(place)
    }

    #[inline]
    fn write_positions(&self, place: Place, positions: &mut Vec<usize>) {
        let mut rest = place.index();
        positions.clear();

        for radix in &self.radices {
            positions.push(rest % radix);
            rest /= radix;
        }
    }

    #[inline]
    fn advance(&mut self, place: Place, _: &[usize], read: Range<WordIndex>) -> Place {
        let steps = read.map(|word| self.strides[word]).sum::<usize>();
        Place::from(place.index() + steps)
    }
}

/// Places that get their numbers when the search reaches them.
#[derive(Debug)]
pub(super) struct FoundPlaces {
    num_words: usize,
    /// The positions at all places, one place after the other. A vector for each place takes more time and memory.
    positions: Vec<usize>,
    /// The places by their positions.
    table: HashTable<Place>,
    end: Place,
    /// The positions that are looked up.
    next: Vec<usize>,
}

impl FoundPlaces {
    /// The places in words of the lengths `lens`.
    pub(super) fn new(lens: impl ExactSizeIterator<Item = usize>) -> FoundPlaces {
        let num_words = lens.len();

        let mut places = FoundPlaces {
            num_words,
            positions: Vec::new(),
            table: HashTable::new(),
            end: Place::default(),
            next: vec![0; num_words],
        };

        places.find_next();
        places.next = lens.collect();
        places.end = places.find_next();

        places
    }

    /// The place with the positions `next`, which gets a number if it has none.
    fn find_next(&mut self) -> Place {
        let hash = |positions: &[usize]| FxBuildHasher.hash_one(positions);
        let at = |place: Place| &self.positions[place.index() * self.num_words..][..self.num_words];
        let num_places = self.table.len();

        let entry = self.table.entry(
            hash(&self.next),
            |&place| at(place) == self.next,
            |&place| hash(at(place)),
        );

        match entry {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let place = Place::from(num_places);
                entry.insert(place);
                self.positions.extend_from_slice(&self.next);

                place
            }
        }
    }
}

impl PlaceNumbers for FoundPlaces {
    type Positions = Vec<usize>;

    fn end(&self) -> Place {
        self.end
    }

    fn count(&self) -> Option<usize> {
        None
    }

    fn find(&mut self, positions: impl Iterator<Item = usize>) -> Place {
        self.next.clear();
        self.next.extend(positions);

        self.find_next()
    }

    fn write_positions(&self, place: Place, positions: &mut Vec<usize>) {
        let start = place.index() * self.num_words;
        positions.clear();
        positions.extend_from_slice(&self.positions[start..start + self.num_words]);
    }

    fn advance(&mut self, _: Place, positions: &[usize], read: Range<WordIndex>) -> Place {
        self.next.clear();
        self.next.extend_from_slice(positions);

        for position in &mut self.next[read] {
            *position += 1;
        }

        self.find_next()
    }
}

/// The most configurations for which there are bits, which take 16 MiB.
const MAX_BITS: usize = 1 << 27;

/// The bits take as much memory as the table once one of this many configurations has been reached.
const BITS_PER_ITEM: usize = 256;

/// The most configurations that are compared one by one.
const MAX_FEW: usize = 16;

/// Pairs of a place and a state.
///
/// The first few are in a list and more of them in a table, so a short search takes little memory. Later, they are in a
/// row of bits if that is short enough.
#[derive(Debug)]
pub(super) struct VisitedPlaces {
    /// The configurations as long as there are few, of which the first `num_few` count.
    few: [(Place, State); MAX_FEW],
    num_few: usize,
    table: FxHashSet<(Place, State)>,
    /// A bit for each configuration, or nothing as long as the table is used.
    bits: FixedBitSet,
    /// The number of bits, unless there would be too many.
    num_bits: Option<usize>,
    num_states: usize,
}

impl VisitedPlaces {
    /// No configurations yet, out of `num_places` places and states below `num_states`.
    pub(super) fn new(num_places: Option<usize>, num_states: usize) -> VisitedPlaces {
        VisitedPlaces {
            few: Default::default(),
            num_few: 0,
            table: FxHashSet::default(),
            bits: FixedBitSet::new(),
            num_bits: num_places
                .and_then(|num_places| num_places.checked_mul(num_states))
                .filter(|&num_bits| num_bits <= MAX_BITS),
            num_states,
        }
    }

    /// Adds a configuration and says whether it is new.
    #[inline]
    pub(super) fn insert(&mut self, place: Place, state: State) -> bool {
        if self.bits.is_empty() {
            return self.insert_into_table(place, state);
        }

        let bit = self.bit(place, state);

        !self.bits.put(bit)
    }

    fn insert_into_table(&mut self, place: Place, state: State) -> bool {
        if self.table.is_empty() {
            if self.few[..self.num_few].contains(&(place, state)) {
                return false;
            }

            if let Some(free) = self.few.get_mut(self.num_few) {
                *free = (place, state);
                self.num_few += 1;

                return true;
            }

            self.table.reserve(2 * MAX_FEW);
            self.table.extend(self.few);
        }

        let is_new = self.table.insert((place, state));

        if let Some(num_bits) = self.num_bits
            && self.table.len() >= num_bits / BITS_PER_ITEM
        {
            self.bits.grow(num_bits);

            for (place, state) in mem::take(&mut self.table) {
                let bit = self.bit(place, state);
                self.bits.insert(bit);
            }
        }

        is_new
    }

    #[inline]
    fn bit(&self, place: Place, state: State) -> usize {
        place.index() * self.num_states + state.index()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// Walks at random from the start of all words to their ends.
    fn walk(mut places: impl PlaceNumbers, lens: &[usize], rng: &mut Xoshiro256PlusPlus) {
        let mut expected = vec![0; lens.len()];
        let mut place = Place::default();

        while expected != lens {
            assert_ne!(place, places.end());

            let mut positions = Default::default();
            places.write_positions(place, &mut positions);
            let positions = positions.as_ref();
            assert_eq!(positions, expected);
            assert_eq!(places.find(expected.iter().copied()), place);

            let start = rng.random_range(0..lens.len());
            let end = rng.random_range(start..=lens.len());

            if (start..end).all(|word| expected[word] < lens[word]) {
                place = places.advance(place, positions, start..end);

                for position in &mut expected[start..end] {
                    *position += 1;
                }
            }
        }

        assert_eq!(place, places.end());
    }

    #[test]
    fn random_walks() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for lens in [&[7][..], &[3, 4], &[0, 5, 0, 2], &[9; 9]] {
            let ranked = RankedPlaces::new(lens.iter().copied()).unwrap();
            walk(ranked, lens, &mut rng);
            walk(FoundPlaces::new(lens.iter().copied()), lens, &mut rng);
        }

        walk(WordPlaces::new(7).unwrap(), &[7], &mut rng);
    }

    #[test]
    fn found_places() {
        let mut places = FoundPlaces::new([99; 2].into_iter());
        let all = || (0..100).flat_map(|first| (0..100).map(move |second| [first, second]));
        let numbers = all().map(|positions| places.find(positions.into_iter()));
        let numbers = numbers.collect::<Vec<_>>();

        for (positions, &place) in all().zip(&numbers) {
            let mut found = Vec::new();
            places.write_positions(place, &mut found);
            assert_eq!(found, positions);
            assert_eq!(places.find(positions.into_iter()), place);
        }
    }

    #[test]
    fn numbers_of_32_bits() {
        let is_ranked = |lens: &[usize]| RankedPlaces::new(lens.iter().copied()).is_some();

        // There are 2^32 places in four words of 255 symbols, one more than fit.
        assert!(!is_ranked(&[255; 4]));
        assert!(is_ranked(&[255, 255, 255, 254]));
        assert!(is_ranked(&[256, 255, 255, 253]));
        assert!(is_ranked(&[]));
    }

    #[test]
    fn against_a_tree_set() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for (num_places, uses_bits) in [(Some(300), true), (Some(MAX_BITS), false), (None, false)] {
            let mut visited = VisitedPlaces::new(num_places, 40);
            let mut expected = BTreeSet::new();

            for _ in 0..2000 {
                let place = Place::from(rng.random_range(0..300));
                let state = State::from_index(rng.random_range(0..40));
                assert_eq!(
                    visited.insert(place, state),
                    expected.insert((place, state))
                );
            }

            assert_eq!(visited.table.is_empty(), uses_bits);
        }
    }
}
