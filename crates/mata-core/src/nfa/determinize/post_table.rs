//! The posts of sets of states, put together from the posts of small blocks of states.
//!
//! A set is cut into patterns, each of them the states of the set in one block. The post of a pattern is computed when
//! the pattern first occurs, from the posts of its two halves, and kept. So the post of a set is the union of only a
//! few posts, which is what makes the construction fast (the method of Four Russians).
//!
//! A post is a list per class with targets, in the order of the classes, and all lists share one vector of chunks. If
//! the automaton is small, a union goes through a matrix of bits with a row per class and a column per state. Otherwise
//! the lists are put into a bucket per class first.

use std::cmp::Ordering;
use std::mem;
use std::ops::Range;

use mata_types::collections::bits::WORD_BITS;
use mata_types::collections::slices::SmallIndex;
use mata_types::ids::{Raw, to_index};

use super::four_russians::sort_cost;
use super::numbering::Numbering;
use super::symbol_classes::{ClassId, SymbolClasses};
use crate::nfa::chunk::{self, Chunk, Collector, GOLDEN, push_state};
use crate::{Delta, State};

/// The targets under one class, a slice of the chunks of a table.
#[derive(Clone, Copy, Debug)]
struct TargetList {
    class: ClassId,
    len: Raw,
    start: usize,
}

impl TargetList {
    /// The list with all chunks from `start` on.
    #[inline]
    fn ending(class: ClassId, chunks: &[Chunk], start: usize) -> TargetList {
        // Faster than `expect`, which would build the error first.
        let Some(len) = Raw::try_from(chunks.len() - start).ok() else {
            unreachable!("the size of a set fits into the number of a state");
        };

        TargetList { class, len, start }
    }

    #[inline]
    fn range(self) -> Range<usize> {
        self.start..self.start + to_index(self.len)
    }
}

/// The transitions of a set of states by classes.
#[derive(Clone, Copy, Debug)]
pub(super) struct ClassPost<'t> {
    lists: &'t [TargetList],
    chunks: &'t [Chunk],
}

impl<'t> ClassPost<'t> {
    /// The number of classes with targets.
    #[inline]
    pub(super) fn len(self) -> usize {
        self.lists.len()
    }

    /// The classes with their targets, in the order of the classes.
    #[inline]
    pub(super) fn iter(self) -> impl Iterator<Item = (ClassId, &'t [Chunk])> {
        self.lists
            .iter()
            .map(move |list| (list.class, &self.chunks[list.range()]))
    }
}

/// The entries of the patterns with more than one state, found by linear probing.
///
/// Most of the lookups of a construction happen here, so it is no hash table of a library.
#[derive(Clone, Debug)]
struct PatternMap {
    /// The number of places is a power of two, or zero as long as the map is empty.
    places: Vec<Option<(Chunk, SmallIndex)>>,
    /// How far a hash is shifted to the right to become a position.
    shift: u32,
    len: usize,
}

impl PatternMap {
    const MIN_PLACES: usize = 64;

    const fn new() -> PatternMap {
        PatternMap {
            places: Vec::new(),
            // Any position will do without places, but it has to be an index.
            shift: u64::BITS - 1,
            len: 0,
        }
    }

    #[inline]
    fn get(&self, pattern: Chunk) -> Option<SmallIndex> {
        let mut position = self.home(pattern);

        while let Some((other, entry)) = *self.places.get(position)? {
            if other == pattern {
                return Some(entry);
            }

            position = self.after(position);
        }

        None
    }

    /// Adds a pattern that is not in the map yet.
    fn insert(&mut self, pattern: Chunk, entry: SmallIndex) {
        if 2 * (self.len + 1) > self.places.len() {
            let num_places = (2 * self.places.len()).max(Self::MIN_PLACES);
            self.shift = u64::BITS - num_places.ilog2();
            let old = mem::replace(&mut self.places, vec![None; num_places]);

            for (pattern, entry) in old.into_iter().flatten() {
                self.put(pattern, entry);
            }
        }

        self.put(pattern, entry);
        self.len += 1;
    }

    fn put(&mut self, pattern: Chunk, entry: SmallIndex) {
        let mut position = self.home(pattern);

        while self.places[position].is_some() {
            position = self.after(position);
        }

        self.places[position] = Some((pattern, entry));
    }

    /// Where the search for a pattern starts, by the upper bits of a product, which depend on all bits of the pattern.
    #[inline]
    fn home(&self, pattern: Chunk) -> usize {
        let hash = (pattern.word as u64).wrapping_mul(GOLDEN) ^ pattern.bits;
        usize::try_from(hash.wrapping_mul(GOLDEN) >> self.shift).expect("a position is an index")
    }

    #[inline]
    fn after(&self, position: usize) -> usize {
        (position + 1) & (self.places.len() - 1)
    }
}

/// A word of a [`Matrix`] that an entry sets.
#[derive(Clone, Copy, Debug)]
struct Cell {
    bits: u64,
    index: usize,
}

/// The words that each entry sets in a [`Matrix`], next to each other, so that a union does not follow the lists.
#[derive(Clone, Debug)]
struct Cells {
    words_per_row: usize,
    items: Vec<Cell>,
    /// The positions of the cells of each entry. An entry for which there was no room has none.
    of_entries: Vec<Range<usize>>,
}

impl Cells {
    /// The cells may take this many times the number of lists and chunks, and the following constant more.
    const MAX_CELLS_PER_ITEM: usize = 2;
    const MIN_ROOM: usize = 1 << 12;

    fn new(words_per_row: usize) -> Cells {
        Cells {
            words_per_row,
            items: Vec::new(),
            of_entries: Vec::new(),
        }
    }

    #[inline]
    fn of(&self, entry: SmallIndex) -> &[Cell] {
        &self.items[self.of_entries[entry.get()].clone()]
    }

    /// Adds the cells of the entry with the lists from `first_list` on, unless they take too much room.
    fn add(&mut self, lists: &[TargetList], first_list: usize, chunks: &[Chunk]) {
        let max_cells = Self::MAX_CELLS_PER_ITEM * (lists.len() + chunks.len()) + Self::MIN_ROOM;
        let lists = &lists[first_list..];
        let num_cells = lists.iter().map(|list| list.range().len()).sum::<usize>();
        let start = self.items.len();

        if start + num_cells <= max_cells {
            for list in lists {
                let row = list.class.index() * self.words_per_row;

                self.items
                    .extend(chunks[list.range()].iter().map(|chunk| Cell {
                        bits: chunk.bits,
                        index: row + chunk.word,
                    }));
            }
        }

        self.of_entries.push(start..self.items.len());
    }
}

/// The posts of single states and of block patterns. They never change, so they share target lists.
#[derive(Clone, Debug)]
struct EntryTable<'a> {
    delta: &'a Delta,
    classes: &'a SymbolClasses,
    lists: Vec<TargetList>,
    /// The chunks of the entries, followed by those of the last union.
    chunks: Vec<Chunk>,
    num_kept_chunks: usize,
    /// The positions in `lists` of the post of each entry.
    posts: Vec<Range<usize>>,
    /// The entry of each state that has one.
    of_states: Vec<Option<SmallIndex>>,
    of_patterns: PatternMap,
    /// Memory for the numbers of the targets of a state.
    numbers: Vec<State>,
    /// The entries once more as cells, for a union in a matrix.
    cells: Option<Cells>,
}

impl EntryTable<'_> {
    /// Removes the chunks that are not of an entry.
    #[inline]
    fn drop_unions(&mut self) {
        self.chunks.truncate(self.num_kept_chunks);
    }

    #[inline]
    fn lists(&self, entry: SmallIndex) -> &[TargetList] {
        &self.lists[self.posts[entry.get()].clone()]
    }

    /// The entry of a pattern, which is computed if the pattern is new.
    #[inline]
    fn entry(&mut self, pattern: Chunk, numbering: &mut Numbering<'_>) -> SmallIndex {
        if pattern.bits.is_power_of_two() {
            let number = pattern.word * WORD_BITS + pattern.bits.trailing_zeros() as usize;

            self.of_states[number].unwrap_or_else(|| self.add_state(number, numbering))
        } else {
            self.of_patterns
                .get(pattern)
                .unwrap_or_else(|| self.add_pattern(pattern, numbering))
        }
    }

    #[cold]
    fn add_state(&mut self, number: usize, numbering: &mut Numbering<'_>) -> SmallIndex {
        let first_list = self.lists.len();
        let post = &self.delta[numbering.states()[number]];

        for (class, targets) in self.classes.targets(post) {
            self.numbers.clear();
            self.numbers
                .extend(targets.iter().map(|&target| numbering.number(target)));

            if !self.numbers.is_sorted() {
                self.numbers.sort_unstable();
            }

            let start = self.chunks.len();

            for number in &self.numbers {
                push_state(&mut self.chunks, start, number.index());
            }

            self.lists
                .push(TargetList::ending(class, &self.chunks, start));
        }

        let entry = self.add_entry(first_list);
        self.of_states[number] = Some(entry);

        entry
    }

    /// Adds the entry of a pattern with at least two states.
    #[cold]
    fn add_pattern(&mut self, pattern: Chunk, numbering: &mut Numbering<'_>) -> SmallIndex {
        let [mut left, mut right] = pattern.halves().map(|half| {
            let entry = self.entry(half, numbering);
            self.posts[entry.get()].clone()
        });

        let first_list = self.lists.len();
        self.lists.reserve(left.len() + right.len());

        // A class with targets in only one of the halves shares their list.
        while !left.is_empty() && !right.is_empty() {
            let [a, b] = [self.lists[left.start], self.lists[right.start]];

            let list = match a.class.cmp(&b.class) {
                Ordering::Less => a,
                Ordering::Greater => b,
                Ordering::Equal => self.unite_two(a, b),
            };

            left.start += usize::from(a.class <= b.class);
            right.start += usize::from(b.class <= a.class);
            self.lists.push(list);
        }

        self.lists.extend_from_within(left);
        self.lists.extend_from_within(right);

        let entry = self.add_entry(first_list);
        self.of_patterns.insert(pattern, entry);

        entry
    }

    /// Adds the entry with all lists from `first_list` on.
    fn add_entry(&mut self, first_list: usize) -> SmallIndex {
        self.posts.push(first_list..self.lists.len());

        if let Some(cells) = &mut self.cells {
            cells.add(&self.lists, first_list, &self.chunks);
        }

        SmallIndex::new(self.posts.len() - 1)
    }

    /// Adds the union of two lists of the same class.
    #[inline]
    fn unite_two(&mut self, left: TargetList, right: TargetList) -> TargetList {
        let start = self.chunks.len();
        let max_len = left.range().len() + right.range().len();
        self.chunks.resize(start + max_len, Chunk::default());

        let (old, new) = self.chunks.split_at_mut(start);
        let len = chunk::unite(&old[left.range()], &old[right.range()], new);
        self.chunks.truncate(start + len);

        TargetList::ending(left.class, &self.chunks, start)
    }
}

/// A union of posts as a matrix of bits with a row per class.
#[derive(Clone, Debug)]
struct Matrix {
    words_per_row: usize,
    /// The rows, which are zero between the unions.
    words: Vec<u64>,
}

impl Matrix {
    /// Larger matrices take more time than the buckets.
    const MAX_WORDS_PER_ROW: usize = 16;
    const MAX_WORDS: usize = 1 << 12;

    fn new(num_classes: usize, words_per_row: usize) -> Matrix {
        Matrix {
            words_per_row,
            words: vec![0; num_classes * words_per_row],
        }
    }

    /// Appends the union of the entries in `parts` to `united`, and its chunks to those of the table.
    fn unite(
        &mut self,
        table: &mut EntryTable<'_>,
        parts: &[SmallIndex],
        united: &mut Vec<TargetList>,
    ) {
        let cells = table.cells.as_ref().expect("a small table has cells");
        let words = self.words.as_mut_slice();

        for &part in parts {
            let cells = cells.of(part);

            if cells.is_empty() {
                for list in table.lists(part) {
                    let row = &mut words[list.class.index() * self.words_per_row..];

                    for chunk in &table.chunks[list.range()] {
                        row[chunk.word] |= chunk.bits;
                    }
                }
            }

            for cell in cells {
                words[cell.index] |= cell.bits;
            }
        }

        for (class, row) in words.chunks_exact_mut(self.words_per_row).enumerate() {
            let start = table.chunks.len();

            for (word, bits) in row.iter_mut().enumerate() {
                if *bits != 0 {
                    table.chunks.push(Chunk { bits: *bits, word });
                    *bits = 0;
                }
            }

            if table.chunks.len() > start {
                united.push(TargetList::ending(
                    ClassId::from(class),
                    &table.chunks,
                    start,
                ));
            }
        }
    }
}

/// A list in a bucket.
#[derive(Clone, Copy, Debug)]
struct Link {
    list: TargetList,
    next: Option<SmallIndex>,
}

/// Target lists in a bucket per class.
#[derive(Clone, Debug)]
struct ClassBuckets {
    /// The first link of each bucket that is not empty.
    heads: Vec<Option<SmallIndex>>,
    links: Vec<Link>,
    /// The classes whose buckets are not empty.
    used: Vec<ClassId>,
    collector: Collector,
}

impl ClassBuckets {
    fn new(num_classes: usize, num_states: usize) -> ClassBuckets {
        ClassBuckets {
            heads: vec![None; num_classes],
            links: Vec::new(),
            used: Vec::new(),
            collector: Collector::new(num_states),
        }
    }

    /// Appends the union of the entries in `parts` to `united`, and the new chunks in it to those of the table.
    fn unite(
        &mut self,
        table: &mut EntryTable<'_>,
        parts: &[SmallIndex],
        united: &mut Vec<TargetList>,
    ) {
        self.links.clear();
        self.used.clear();

        for &part in parts {
            for &list in table.lists(part) {
                let head = &mut self.heads[list.class];

                if head.is_none() {
                    self.used.push(list.class);
                }

                self.links.push(Link { list, next: *head });
                *head = Some(SmallIndex::new(self.links.len() - 1));
            }
        }

        // Many classes are listed anew, which is cheaper than sorting them.
        if sort_cost(self.used.len()) <= self.heads.len() {
            self.used.sort_unstable();
        } else {
            let classes = (0..self.heads.len()).map(ClassId::from);
            self.used.clear();
            self.used
                .extend(classes.filter(|&class| self.heads[class].is_some()));
        }

        for &class in &self.used {
            let head = self.heads[class]
                .take()
                .expect("the bucket of a used class is not empty");

            let first = self.links[head.get()];

            let list = match first.next.map(|next| self.links[next.get()]) {
                None => first.list,
                Some(Link { list, next: None }) => table.unite_two(first.list, list),
                Some(_) => {
                    let mut link = Some(first);

                    while let Some(Link { list, next }) = link {
                        for &chunk in &table.chunks[list.range()] {
                            self.collector.add(chunk);
                        }

                        link = next.map(|next| self.links[next.get()]);
                    }

                    let start = table.chunks.len();
                    self.collector.drain(|chunk| table.chunks.push(chunk));

                    TargetList::ending(class, &table.chunks, start)
                }
            };

            united.push(list);
        }
    }
}

/// How the lists of several entries are united.
#[derive(Clone, Debug)]
enum Union {
    Matrix(Matrix),
    Buckets(ClassBuckets),
}

/// The table of the posts of block patterns.
#[derive(Clone, Debug)]
pub(super) struct PostTable<'a> {
    entries: EntryTable<'a>,
    union: Union,
    block_size: u32,
    /// The entries of the current set.
    parts: Vec<SmallIndex>,
    /// The post of the current set, if it has several entries.
    united: Vec<TargetList>,
}

impl<'a> PostTable<'a> {
    /// A table for sets of states below `num_states`, with a block of one state, which means that nothing is kept.
    pub(super) fn new(
        delta: &'a Delta,
        classes: &'a SymbolClasses,
        num_states: usize,
    ) -> PostTable<'a> {
        let words_per_row = num_states.div_ceil(WORD_BITS);
        let is_small = words_per_row <= Matrix::MAX_WORDS_PER_ROW
            && classes.len() * words_per_row <= Matrix::MAX_WORDS;

        PostTable {
            entries: EntryTable {
                delta,
                classes,
                lists: Vec::new(),
                chunks: Vec::new(),
                num_kept_chunks: 0,
                posts: Vec::new(),
                of_states: vec![None; num_states],
                of_patterns: PatternMap::new(),
                numbers: Vec::new(),
                cells: is_small.then(|| Cells::new(words_per_row)),
            },
            union: if is_small {
                Union::Matrix(Matrix::new(classes.len(), words_per_row))
            } else {
                Union::Buckets(ClassBuckets::new(classes.len(), num_states))
            },
            block_size: 1,
            parts: Vec::new(),
            united: Vec::new(),
        }
    }

    pub(super) fn block_size(&self) -> u32 {
        self.block_size
    }

    /// Cuts the sets into blocks of `block_size` states from now on, a power of two up to 64.
    pub(super) fn set_block_size(&mut self, block_size: u32) {
        self.block_size = block_size;
    }

    /// How many posts the last union had.
    #[inline]
    pub(super) fn num_parts(&self) -> usize {
        self.parts.len()
    }

    /// The post of a set of numbers.
    #[inline]
    pub(super) fn post(
        &mut self,
        states: &[Chunk],
        numbering: &mut Numbering<'_>,
    ) -> ClassPost<'_> {
        self.entries.drop_unions();
        self.parts.clear();

        for &chunk in states {
            for pattern in chunk.patterns(self.block_size) {
                self.parts.push(self.entries.entry(pattern, numbering));
            }
        }

        self.entries.num_kept_chunks = self.entries.chunks.len();

        let lists = match *self.parts {
            [] => &[],
            [entry] => self.entries.lists(entry),
            _ => {
                self.united.clear();

                match &mut self.union {
                    Union::Matrix(matrix) => {
                        matrix.unite(&mut self.entries, &self.parts, &mut self.united);
                    }
                    Union::Buckets(buckets) => {
                        buckets.unite(&mut self.entries, &self.parts, &mut self.united);
                    }
                }

                &self.united
            }
        };

        ClassPost {
            lists,
            chunks: &self.entries.chunks,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::nfa::RandomShape;
    use crate::{Nfa, Symbol};

    fn random_set(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> BTreeSet<usize> {
        let density = rng.random_range(0.0..1.0_f64).powi(3);

        (0..num_states)
            .filter(|_| rng.random_bool(density))
            .collect()
    }

    /// Compares the posts of sets with the unions of the targets of their states.
    fn check(nfa: &Nfa, sets: impl IntoIterator<Item = (u32, BTreeSet<usize>)>) {
        let classes = SymbolClasses::new(&nfa.delta, None);
        let mut numbering = Numbering::identity(nfa);
        let mut table = PostTable::new(&nfa.delta, &classes, nfa.num_states());

        for (block_size, set) in sets {
            table.set_block_size(block_size);
            let mut chunks = Vec::new();

            for &state in &set {
                push_state(&mut chunks, 0, state);
            }

            let post = table.post(&chunks, &mut numbering);
            let found = post
                .iter()
                .map(|(class, targets)| {
                    assert!(targets.is_sorted_by(|a, b| a.word < b.word));
                    let states = targets.iter().flat_map(|chunk| chunk.states());

                    (classes.representative(class), states.collect())
                })
                .collect::<Vec<_>>();

            let expected = (0..classes.len())
                .map(|class| classes.representative(ClassId::from(class)))
                .map(|symbol| {
                    let targets = set
                        .iter()
                        .flat_map(|&state| nfa.delta[State::from_index(state)].targets(symbol));

                    (symbol, targets.map(|target| target.index()).collect())
                })
                .filter(|(_, targets): &(_, BTreeSet<_>)| !targets.is_empty())
                .collect::<Vec<_>>();

            assert_eq!(found.len(), post.len());
            assert_eq!(found, expected);
        }
    }

    fn check_random(seed: u32, num_states: usize, num_symbols: usize) {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed.into());
        let shape = RandomShape {
            num_states,
            num_symbols,
            num_transitions: rng.random_range(0..4 * num_states) / num_symbols,
            num_finals: 1,
        };

        let nfa = Nfa::random(shape, seed);
        let sets = (0..40).map(|_| {
            (
                1 << rng.random_range(0..7),
                random_set(&mut rng, num_states),
            )
        });

        check(&nfa, sets);
    }

    #[test]
    fn posts_in_a_matrix() {
        for (seed, num_states) in (0..60).zip(1..) {
            check_random(seed, num_states, 3);
            check_random(seed, 300, 50);
        }
    }

    #[test]
    fn posts_in_buckets() {
        for seed in 0..5 {
            check_random(seed, 1_500, 3);
            check_random(seed, 1_100, 200);
        }
    }

    #[test]
    fn no_room_for_cells() {
        let mut nfa = Nfa::with_states(1_000);
        let mut insert = |source, symbol, target| {
            nfa.delta.insert(source, Symbol::new(symbol), target);
        };

        // All patterns share the long list of the first state, and the one of state 100 fills most of the matrix.
        for target in (0..1_000).step_by(64) {
            insert(0, 0, target);
            insert(100, 0, target);
        }

        (1..16).for_each(|state| insert(state, 1, state));

        let sets = (1..2_000_usize).map(|set| {
            let states = (0..16).filter(move |state| (32 * set + 1) >> state & 1 != 0);
            (16, states.chain([100]).collect())
        });

        check(&nfa, sets);
    }
}
