//! Relations on numbers, such as simulations on the states of an automaton, in the forms in which they are computed and
//! read.

use std::hash::Hash;
use std::iter;

use indexmap::IndexSet;
use mata_types::collections::bits::{self, BitMatrix, WORD_BITS};
use mata_types::collections::partition::Block;
use mata_types::collections::slices::Slices;
use mata_types::{Renaming, State};
use rustc_hash::FxBuildHasher;

/// A relation on the numbers from 0 to `num_elements() - 1`, such as the states of an automaton.
pub trait Relation {
    /// The number of elements.
    fn num_elements(&self) -> usize;

    /// Whether `row` is related to `column`. In a simulation, whether `column` simulates `row`. A number that is no
    /// element is related to nothing.
    fn get(&self, row: usize, column: usize) -> bool;

    /// Whether `row` is related to a column, for many columns. It answers as [`get`](Relation::get) does.
    #[doc(hidden)]
    #[inline]
    fn is_related_to(&self, row: usize) -> impl Fn(usize) -> bool {
        move |column| self.get(row, column)
    }

    /// The least element that each element is related to in both directions, for a preorder.
    fn symmetric_quotient_projection(&self) -> Vec<usize> {
        (0..self.num_elements())
            .map(|element| {
                (0..element)
                    .find(|&other| self.get(element, other) && self.get(other, element))
                    .unwrap_or(element)
            })
            .collect()
    }
}

/// A relation on the numbers from 0 to `num_elements() - 1`, as a partition of them and a relation on its blocks.
///
/// Two elements are in the same block if each of them is related to the other, and only then. The memory is linear in
/// the elements and the related pairs of blocks, where a [`BinaryRelation`] takes a bit for every pair of elements.
#[derive(Clone, Debug)]
pub struct PartitionRelation {
    block_of: Vec<Block>,
    /// The blocks that each block is related to, ascending.
    related: Slices<Block>,
}

impl PartitionRelation {
    /// The relation with the given blocks of the elements and, for each block, the blocks it is related to, ascending.
    pub(crate) fn new(
        block_of: Vec<Block>,
        rows: impl IntoIterator<Item: IntoIterator<Item = Block>>,
    ) -> PartitionRelation {
        PartitionRelation {
            block_of,
            related: rows.into_iter().collect(),
        }
    }

    /// Relates the elements by the order of their keys.
    pub(crate) fn from_keys<K: PartialOrd + Eq + Hash>(
        keys: impl IntoIterator<Item = K>,
    ) -> PartitionRelation {
        let mut blocks: IndexSet<K, FxBuildHasher> = IndexSet::default();
        let block_of = keys
            .into_iter()
            .map(|key| Block::from(blocks.insert_full(key).0))
            .collect();

        let rows = blocks.iter().map(|key| {
            let related = blocks
                .iter()
                .enumerate()
                .filter(move |&(_, other)| key <= other);

            related.map(|(block, _)| Block::from(block))
        });

        PartitionRelation::new(block_of, rows)
    }

    /// The number of blocks.
    #[must_use]
    pub fn num_blocks(&self) -> usize {
        self.related.num_slices()
    }

    /// The block of `element`, or `None` if there is no such element.
    #[must_use]
    #[inline]
    pub fn block_of(&self, element: usize) -> Option<usize> {
        self.block_of.get(element).map(|block| block.index())
    }

    /// The block of every element.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.block_of
    }

    /// The blocks whose elements the elements of `block` are related to, ascending.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn related_blocks(&self, block: Block) -> &[Block] {
        self.related.get(block.index())
    }

    /// The least element of each block.
    #[doc(hidden)]
    #[must_use]
    pub fn least_elements(&self) -> Vec<usize> {
        let mut least = vec![self.num_elements(); self.num_blocks()];

        for (element, &block) in self.block_of.iter().enumerate().rev() {
            least[block] = element;
        }

        least
    }
}

impl Relation for PartitionRelation {
    fn num_elements(&self) -> usize {
        self.block_of.len()
    }

    #[inline]
    fn get(&self, row: usize, column: usize) -> bool {
        let [row, column] = [row, column].map(|element| self.block_of.get(element));

        row.zip(column)
            .is_some_and(|(&row, column)| self.related_blocks(row).binary_search(column).is_ok())
    }

    fn symmetric_quotient_projection(&self) -> Vec<usize> {
        let least_of_block = self.least_elements();

        let least_of_class = (0..self.num_blocks())
            .map(|block| {
                let related = self.related.get(block);

                // A block is also related to all that its related blocks are related to. So another block is related
                // to it as well if both have the same number of related blocks.
                let equivalent = related
                    .iter()
                    .filter(|&&other| self.related_blocks(other).len() == related.len());

                equivalent
                    .map(|&other| least_of_block[other])
                    .min()
                    .expect("a block is related to itself")
            })
            .collect::<Vec<_>>();

        self.block_of
            .iter()
            .map(|&block| least_of_class[block])
            .collect()
    }
}

/// The classes of the elements related in both directions, as
/// [`equivalence_classes`](BinaryRelation::equivalence_classes) finds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquivalenceClasses {
    /// The class of each element.
    pub class_of: Vec<usize>,
    /// The first element of each class.
    pub heads: Vec<usize>,
}

/// A relation on the numbers from 0 to `num_elements() - 1`, as a bit per pair.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BinaryRelation {
    size: usize,
    rows: BitMatrix,
}

impl BinaryRelation {
    /// The relation on `size` elements that has all pairs or none.
    #[doc(hidden)]
    #[must_use]
    pub fn new(size: usize, value: bool) -> BinaryRelation {
        let mut rows = BitMatrix::new(size, size);

        if value {
            rows.words_mut().fill(!0);

            for row in 0..size {
                if let Some(last) = rows.row_mut(row).last_mut() {
                    *last = bits::last_word_mask(size);
                }
            }
        }

        BinaryRelation { size, rows }
    }

    /// The relation with the given rows of bits, whose bits past the last element are zero.
    pub(crate) fn from_rows(size: usize, rows: BitMatrix) -> BinaryRelation {
        BinaryRelation { size, rows }
    }

    /// Relates `row` to `column`, or not.
    ///
    /// # Panics
    ///
    /// If `row` or `column` is not below [`num_elements`](Relation::num_elements).
    #[doc(hidden)]
    #[inline]
    pub fn set(&mut self, row: usize, column: usize, value: bool) {
        assert!(
            column < self.size,
            "the column is an element of the relation"
        );
        let word = &mut self.rows.row_mut(row)[column / WORD_BITS];
        let bit = 1 << (column % WORD_BITS);

        if value {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    /// Whether `row` and `column` are related in both directions.
    #[must_use]
    pub fn is_symmetric_at(&self, row: usize, column: usize) -> bool {
        self.get(row, column) && self.get(column, row)
    }

    /// The elements that `row` is related to, ascending. A number that is no element is related to nothing.
    pub fn row(&self, row: usize) -> impl Iterator<Item = usize> {
        bits::ones_of_row(self.row_words_or_none(row))
    }

    /// The bits of `row`, as [`words`](BinaryRelation::words) has them.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn row_words(&self, row: usize) -> &[u64] {
        self.rows.row(row)
    }

    /// The bits of `row`. A number that is no element has none.
    fn row_words_or_none(&self, row: usize) -> &[u64] {
        if row < self.size {
            self.row_words(row)
        } else {
            &[]
        }
    }

    /// The rows of bits one after the other, each in `num_elements().div_ceil(64)` words. The lowest bit of a word
    /// belongs to the smallest element.
    #[doc(hidden)]
    #[must_use]
    pub fn words(&self) -> &[u64] {
        self.rows.words()
    }

    /// The related pairs, by ascending row and then column.
    pub fn iter(&self) -> impl Iterator<Item = (usize, usize)> {
        (0..self.size).flat_map(|row| iter::repeat(row).zip(self.row(row)))
    }

    /// The relation with every pair turned around.
    #[must_use]
    pub fn transposed(&self) -> BinaryRelation {
        let mut transposed = BinaryRelation::new(self.size, false);
        for (row, column) in self.iter() {
            transposed.rows.insert(column, row);
        }

        transposed
    }

    /// Puts every element, in ascending order, into the first class whose head it is related to in both directions, or
    /// into a new one that it heads.
    #[must_use]
    pub fn equivalence_classes(&self) -> EquivalenceClasses {
        let mut heads: Vec<usize> = Vec::new();
        let class_of = (0..self.size)
            .map(|element| {
                let class = heads
                    .iter()
                    .position(|&head| self.is_symmetric_at(element, head));

                class.unwrap_or_else(|| {
                    heads.push(element);
                    heads.len() - 1
                })
            })
            .collect();

        EquivalenceClasses { class_of, heads }
    }
}

impl Relation for BinaryRelation {
    fn num_elements(&self) -> usize {
        self.size
    }

    #[inline]
    fn get(&self, row: usize, column: usize) -> bool {
        row < self.size && column < self.size && self.rows.get(row, column)
    }

    #[inline]
    fn is_related_to(&self, row: usize) -> impl Fn(usize) -> bool {
        let words = self.row_words_or_none(row);

        // The bits past the last element are zero.
        move |column| column / WORD_BITS < words.len() && bits::is_set(words, column)
    }

    fn symmetric_quotient_projection(&self) -> Vec<usize> {
        let mut projection = vec![None; self.size];

        for head in 0..self.size {
            if projection[head].is_some() {
                continue;
            }

            projection[head] = Some(head);

            let first_word = head / WORD_BITS;
            bits::ones_of_row(&self.rows.row(head)[first_word..])
                .map(|bit| first_word * WORD_BITS + bit)
                .filter(|&element| element > head && self.get(element, head))
                .for_each(|element| projection[element] = Some(head));
        }

        projection
            .into_iter()
            .map(|head| head.expect("an element takes itself unless a smaller one took it"))
            .collect()
    }
}

/// The result takes a bit for every pair of elements, 125 GB for a million of them.
impl From<&PartitionRelation> for BinaryRelation {
    fn from(relation: &PartitionRelation) -> BinaryRelation {
        let size = relation.num_elements();
        let mut elements = BitMatrix::new(relation.num_blocks(), size);
        for (element, block) in relation.blocks().iter().enumerate() {
            elements.insert(block.index(), element);
        }

        let mut related = BitMatrix::new(relation.num_blocks(), size);

        for block in 0..relation.num_blocks() {
            for other in relation.related_blocks(Block::from(block)) {
                bits::unite(related.row_mut(block), elements.row(other.index()));
            }
        }

        let mut rows = BitMatrix::new(size, size);
        for (element, block) in relation.blocks().iter().enumerate() {
            rows.row_mut(element)
                .copy_from_slice(related.row(block.index()));
        }

        BinaryRelation::from_rows(size, rows)
    }
}

impl From<Simulation> for BinaryRelation {
    fn from(simulation: Simulation) -> BinaryRelation {
        match simulation {
            Simulation::States(relation) => relation,
            Simulation::Blocks(relation) => BinaryRelation::from(&relation),
        }
    }
}

/// A simulation, in the form in which it was computed.
#[derive(Clone, Debug)]
pub enum Simulation {
    /// A bit per pair of states.
    States(BinaryRelation),
    /// A partition of the states and a relation on its blocks.
    Blocks(PartitionRelation),
}

impl Relation for Simulation {
    fn num_elements(&self) -> usize {
        match self {
            Simulation::States(relation) => relation.num_elements(),
            Simulation::Blocks(relation) => relation.num_elements(),
        }
    }

    #[inline]
    fn get(&self, row: usize, column: usize) -> bool {
        match self {
            Simulation::States(relation) => relation.get(row, column),
            Simulation::Blocks(relation) => relation.get(row, column),
        }
    }

    fn symmetric_quotient_projection(&self) -> Vec<usize> {
        match self {
            Simulation::States(relation) => relation.symmetric_quotient_projection(),
            Simulation::Blocks(relation) => relation.symmetric_quotient_projection(),
        }
    }
}

/// Posts with fewer targets are left to queries of the relation.
const MIN_WIDTH: usize = 16;

/// The most classes that get rows, which then take at most 8 MiB.
const MAX_CLASSES: usize = 8192;

/// The rows are built when they replace at least this many queries per pair of classes.
const MIN_QUERIES_PER_PAIR: usize = 4;

/// A simulation among the classes of a quotient, to drop the simulated targets of wide posts a word at a time.
///
/// A post of a quotient only needs the target classes that no other target class of the post simulates. Finding them
/// takes the square of the number of target classes in queries of the relation, but only one intersection of two rows
/// of bits per target class here.
#[derive(Clone, Debug)]
pub struct ClassRows<'a> {
    classes: &'a Renaming,
    /// Row `c` holds the other classes that simulate class `c`.
    simulators: BitMatrix,
    /// The target classes of one post.
    targets: Vec<u64>,
}

impl<'a> ClassRows<'a> {
    /// The rows for `classes`, or `None` if they are not expected to pay off.
    ///
    /// The `posts` are the targets of the representatives under each symbol, and all of them are in a class.
    pub fn new<'b>(
        relation: &impl Relation,
        classes: &'a Renaming,
        posts: impl Iterator<Item = &'b [State]> + Clone,
    ) -> Option<ClassRows<'a>> {
        let num_classes = classes.num_new_states();
        if num_classes == 0 || num_classes > MAX_CLASSES {
            return None;
        }

        let min_queries = MIN_QUERIES_PER_PAIR * num_classes * num_classes;
        let wide_posts = posts.filter(|targets| ClassRows::is_for(targets.len()));
        if !is_reached(min_queries, wide_posts.clone().map(<[State]>::len)) {
            return None;
        }

        // Many targets of a post may share a class, so the exact widths are only counted once the bound is passed.
        let mut targets = vec![0; num_classes.div_ceil(WORD_BITS)];
        let widths = wide_posts.map(|post| {
            targets.fill(0);
            for target in post {
                bits::insert(&mut targets, classes.class_of(*target).index());
            }

            targets.iter().map(|word| word.count_ones() as usize).sum()
        });
        if !is_reached(min_queries, widths) {
            return None;
        }

        let representatives = classes.representatives().collect::<Vec<_>>();
        let mut simulators = BitMatrix::new(num_classes, num_classes);

        for (class, representative) in representatives.iter().enumerate() {
            let is_simulated_by = relation.is_related_to(representative.index());

            for (other, simulating) in representatives.iter().enumerate() {
                if class != other && is_simulated_by(simulating.index()) {
                    simulators.insert(class, other);
                }
            }
        }

        Some(ClassRows {
            classes,
            simulators,
            targets,
        })
    }

    /// Whether the rows are for posts with `width` targets. Narrower ones are faster to do by queries of the relation.
    #[must_use]
    pub fn is_for(width: usize) -> bool {
        width >= MIN_WIDTH
    }

    /// The classes of `targets` that no other one of them simulates, ascending.
    pub fn unsimulated(&mut self, targets: &[State]) -> impl Iterator<Item = State> {
        self.targets.fill(0);
        let mut first_word = self.targets.len();
        let mut last_word = 0;

        for target in targets {
            let class = self.classes.class_of(*target).index();
            bits::insert(&mut self.targets, class);
            first_word = first_word.min(class / WORD_BITS);
            last_word = last_word.max(class / WORD_BITS + 1);
        }

        let words = first_word.min(last_word)..last_word;
        let targets = &self.targets[words.clone()];
        let simulators = &self.simulators;

        bits::ones_of_row(targets)
            .map(move |position| first_word * WORD_BITS + position)
            .filter(move |&class| {
                let simulators = &simulators.row(class)[words.clone()];

                simulators
                    .iter()
                    .zip(targets)
                    .all(|(simulators, targets)| simulators & targets == 0)
            })
            .map(State::from_index)
    }
}

/// Whether the squares of `widths` add up to `min_queries`.
fn is_reached(min_queries: usize, widths: impl Iterator<Item = usize>) -> bool {
    widths
        .scan(0, |queries, width| {
            *queries += width * width;
            Some(*queries)
        })
        .any(|queries| queries >= min_queries)
}

#[cfg(test)]
mod tests {
    use mata_types::Symbol;
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::Lts;

    /// The targets of random posts that no other target simulates.
    #[test]
    fn unsimulated_classes() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(4);

        for num_states in [20, 40, 64, 65, 130, 200] {
            let transitions = (0..2 * num_states)
                .map(|_| {
                    let [source, target] = [(); 2].map(|()| rng.random_range(0..num_states));
                    let label = Symbol::new(rng.random_range(0..2));

                    (State::from_index(source), label, State::from_index(target))
                })
                .collect::<Vec<_>>();

            let simulation = Lts::new(num_states, transitions).simulation(|_| ());
            let classes = Renaming::merging(num_states, simulation.symmetric_quotient_projection());
            let representatives = classes.representatives().collect::<Vec<_>>();

            let posts = (0..150)
                .map(|_| {
                    State::first(num_states)
                        .filter(|_| rng.random_ratio(4, 5))
                        .collect()
                })
                .collect::<Vec<Vec<_>>>();

            let mut class_rows =
                ClassRows::new(&simulation, &classes, posts.iter().map(Vec::as_slice)).unwrap();

            for post in &posts {
                let targets = State::first(representatives.len())
                    .filter(|class| {
                        post.iter()
                            .any(|target| classes.class_of(*target) == *class)
                    })
                    .collect::<Vec<_>>();

                let is_simulated = |class: State| {
                    targets.iter().any(|&other| {
                        let [row, column] =
                            [class, other].map(|class| representatives[class.index()].index());

                        other != class && simulation.get(row, column)
                    })
                };

                let expected = targets
                    .iter()
                    .copied()
                    .filter(|&class| !is_simulated(class))
                    .collect::<Vec<_>>();

                assert!(!expected.is_empty() && expected.len() < targets.len());
                assert_eq!(class_rows.unsimulated(post).collect::<Vec<_>>(), expected);
            }

            assert_eq!(class_rows.unsimulated(&[]).count(), 0);
        }
    }

    #[test]
    fn rows_that_do_not_pay_off() {
        let simulation = Lts::new(100, [] as [(State, Symbol, State); 0]).simulation(|_| ());
        let states = State::first(100).collect::<Vec<_>>();
        let own_classes = Renaming::merging(100, 0..100);

        let rows = |classes, posts: &[&[State]]| {
            ClassRows::new(&simulation, classes, posts.iter().copied()).is_some()
        };

        let [narrow, wide] = [&states[..2], &states[..]].map(|targets| [targets; 100]);
        assert!(rows(&own_classes, &wide));
        assert!(!rows(&own_classes, &narrow));
        assert!(!rows(&own_classes, &[]));

        let no_classes = Renaming::merging(0, [None; 100]);
        assert!(!rows(&no_classes, &wide));

        // The first half of the states and one more are in one class.
        let classes = Renaming::merging(100, (0..100).map(|state| state.max(50)));
        let [equivalent, different] = [&states[..50], &states[50..]].map(|targets| [targets; 100]);
        assert!(!rows(&classes, &equivalent));
        assert!(rows(&classes, &different));
    }
}
