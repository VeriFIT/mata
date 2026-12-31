//! The simulation as a row of bits per state, refined a row at a time.
//!
//! The rows are the greatest fixpoint in which `q` is in the row of `p` only if, for every transition from `p` to `r`,
//! `q` has a transition with the same label to a state in the row of `r`. A state is refined again only after the row
//! of one of its successors has changed. Of the states that wait for it, the first one in an order that puts targets
//! before their sources comes next, so most rows settle before those that depend on them.

use std::num::NonZero;
use std::ops::Range;

use fixedbitset::FixedBitSet;
use mata_types::State;
use mata_types::collections::bits::{self, BitMatrix, WORD_BITS};
use mata_types::ids::{Raw, to_index};

use crate::lts::{Label, Lts, offset};
use crate::{BinaryRelation, PartitionRelation};

/// Systems with at most this many states always use the rows.
const MAX_SMALL_STATES: usize = 256;

/// The most words of the rows of a sparse system with more states, 2 MiB.
const MAX_SPARSE_WORDS: usize = 1 << 18;

/// The most transitions per state of a sparse system.
const MAX_SPARSE_DEGREE: usize = 4;

/// The bounds of a system that is neither small nor sparse. Where nearly all states are similar, the refinement ends
/// with a few blocks at once and the rows are far slower. This is likelier with few labels. The other bounds limit the
/// words that one round over all states reads.
const MIN_DENSE_LABELS: usize = 12;
const MAX_DENSE_WORDS: usize = 1 << 20;
const MAX_DENSE_LABEL_WORDS: usize = 1 << 16;
const MAX_DENSE_TRANSITION_WORDS: usize = 1 << 24;

/// There is a row of predecessors for every label and state if these rows take at most this many words, or are at most
/// [`MAX_PREDECESSOR_ROWS_PER_TARGET`] times as many as the labels and states that some transition has. Otherwise only
/// the latter get a row.
const MAX_PREDECESSOR_WORDS: usize = 1 << 15;
const MAX_PREDECESSOR_ROWS_PER_TARGET: usize = 4;

/// Whether the rows are expected to be faster than the refinement of a partition.
pub(crate) fn is_expected_faster(lts: &Lts) -> bool {
    let states = lts.num_states();
    let words_per_row = states.div_ceil(WORD_BITS);
    let is_small = states <= MAX_SMALL_STATES;
    let is_sparse = states * words_per_row <= MAX_SPARSE_WORDS
        && lts.num_transitions() <= MAX_SPARSE_DEGREE * states;
    let is_dense = lts.num_labels() >= MIN_DENSE_LABELS
        && states * words_per_row <= MAX_DENSE_WORDS
        && lts.num_labels() * words_per_row <= MAX_DENSE_LABEL_WORDS
        && lts.num_transitions() * words_per_row <= MAX_DENSE_TRANSITION_WORDS;

    is_small || is_sparse || is_dense
}

/// How often the row of a state has changed.
type Version = NonZero<Raw>;

/// The words of a row that are not zero.
enum NonzeroWords {
    /// A single word, as in most rows of a sparse system.
    One { position: u32, word: u64 },
    /// Those with the given places among the words of all rows.
    Several(Range<Raw>),
    /// All words of the row.
    All,
}

/// The predecessors under each label of each state as rows of bits.
struct LabelPredecessors {
    rows: BitMatrix,
    /// The words that are not zero in each row.
    nonzero: Vec<NonzeroWords>,
    /// The ones of the rows with several of them, with their positions in the row.
    words: Vec<(u32, u64)>,
}

impl LabelPredecessors {
    /// The predecessors of a state under a label get the row that `row_of` gives, which is below `num_rows`.
    fn new(
        lts: &Lts,
        num_rows: usize,
        row_of: impl Fn(Label, State) -> usize,
    ) -> LabelPredecessors {
        let mut rows = BitMatrix::new(num_rows, lts.num_states());

        for state in lts.states() {
            for post in lts.posts(state) {
                for &target in post.targets {
                    rows.insert(row_of(post.label, target), state.index());
                }
            }
        }

        let mut words = Vec::new();
        let nonzero = (0..num_rows)
            .map(|row| {
                let row = rows.row(row);
                if let [word] = *row {
                    return NonzeroWords::One { position: 0, word };
                }

                let first = words.len();
                let positions = (0..).zip(row.iter().copied());
                words.extend(positions.filter(|&(_, word)| word != 0));

                match words[first..] {
                    [(position, word)] => {
                        words.truncate(first);
                        NonzeroWords::One { position, word }
                    }
                    ref all if all.len() == row.len() => {
                        words.truncate(first);
                        NonzeroWords::All
                    }
                    _ => NonzeroWords::Several(offset(first)..offset(words.len())),
                }
            })
            .collect();

        LabelPredecessors {
            rows,
            nonzero,
            words,
        }
    }

    /// Replaces the states in `sources` by the predecessors under a label of the states in `simulators`.
    ///
    /// Only the states in `entered` have any, in the rows that `rows_of_word` gives for the label.
    #[inline]
    fn collect<Row: Fn(usize) -> usize>(
        &self,
        sources: &mut [u64],
        simulators: &[u64],
        entered: &[u64],
        rows_of_word: impl Fn(usize) -> Row,
    ) {
        sources.fill(0);

        for (word, (simulators, entered)) in simulators.iter().zip(entered).enumerate() {
            let common = simulators & entered;
            if common == 0 {
                continue;
            }

            let row_of = rows_of_word(word);
            for bit in bits::ones(common) {
                self.unite(sources, row_of(bit));
            }
        }
    }

    /// Adds the predecessors in row `index` to `states`.
    #[inline]
    fn unite(&self, states: &mut [u64], index: usize) {
        match &self.nonzero[index] {
            &NonzeroWords::One { position, word } => states[position as usize] |= word,
            NonzeroWords::Several(places) => {
                for &(position, word) in &self.words[to_index(places.start)..to_index(places.end)] {
                    states[position as usize] |= word;
                }
            }
            NonzeroWords::All => bits::unite(states, self.rows.row(index)),
        }
    }
}

/// The rows during the refinement.
struct Rows<'a> {
    lts: &'a Lts,
    /// Row `a` holds the states that a transition with label `a` enters.
    entered: BitMatrix,
    /// Row `p` holds the states that may still simulate `p`.
    simulators: BitMatrix,
    /// The version of each row, or `None` for one that holds only its state and so never changes again.
    versions: Vec<Option<Version>>,
}

impl<'a> Rows<'a> {
    /// Starts with the pairs of `initial` in which the simulating state has all labels of the other one.
    fn new(lts: &'a Lts, initial: &PartitionRelation, entered: BitMatrix) -> Rows<'a> {
        let states = lts.num_states();
        let mut with_label = BitMatrix::new(lts.num_labels(), states);

        for state in lts.states() {
            for label in lts.labels(state) {
                with_label.insert(label.index(), state.index());
            }
        }

        let mut blocks = BitMatrix::new(initial.num_blocks(), states);
        for (state, block) in initial.blocks().iter().enumerate() {
            blocks.insert(block.index(), state);
        }

        let mut simulators = BitMatrix::new(states, states);
        let versions = lts
            .states()
            .map(|state| {
                let row = simulators.row_mut(state.index());
                for block in initial.related_blocks(initial.blocks()[state]) {
                    bits::unite(row, blocks.row(block.index()));
                }

                for label in lts.labels(state) {
                    bits::intersect(row, with_label.row(label.index()));
                }

                has_other_simulator(row, state).then_some(Version::MIN)
            })
            .collect();

        Rows {
            lts,
            entered,
            simulators,
            versions,
        }
    }

    /// Refines the rows to the fixpoint.
    ///
    /// The predecessors of a state in `entered` under a label get a row below `num_rows`. The number of the row comes
    /// from `rows_of_word`, for the label and the word that holds the state, and then from the bit of the state.
    fn refine<Row: Fn(usize) -> usize>(
        mut self,
        num_rows: usize,
        rows_of_word: impl Fn(Label, usize) -> Row,
    ) -> BinaryRelation {
        let states = self.lts.num_states();
        let row_of = |label, state: State| {
            let row_of_bit = rows_of_word(label, state.index() / WORD_BITS);
            row_of_bit(state.index() % WORD_BITS)
        };

        let predecessors = LabelPredecessors::new(self.lts, num_rows, row_of);
        let sources = self.lts.sources();

        // Row `row_of(a, r)` holds the predecessors under `a` of the simulators of `r`, as of a version of the row of
        // `r`, so that all states with a transition to `r` under `a` share it.
        let mut matching = BitMatrix::new(num_rows, states);
        let mut matching_versions: Vec<Option<Version>> = vec![None; num_rows];

        let mut row = vec![0; self.simulators.words_per_row()];

        // A row depends on those of the targets, so that each one is computed only once without cycles.
        let order = self.lts.targets_first();
        let mut positions = vec![0; states];

        for (position, &state) in order.iter().enumerate() {
            positions[state] = position;
        }

        // The positions of the states whose rows may have to change. `minimum` is slower than the iterator.
        let mut to_check = FixedBitSet::with_capacity(states);
        to_check.insert_range(..);

        while let Some(position) = to_check.ones().next() {
            to_check.remove(position);
            let state = order[position];

            let Some(version) = self.versions[state] else {
                continue;
            };

            row.copy_from_slice(self.simulators.row(state.index()));

            for post in self.lts.posts(state) {
                for &target in post.targets {
                    let target_row = row_of(post.label, target);
                    let Some(target_version) = self.versions[target] else {
                        bits::intersect(&mut row, predecessors.rows.row(target_row));
                        continue;
                    };

                    if matching_versions[target_row] != Some(target_version) {
                        matching_versions[target_row] = Some(target_version);
                        predecessors.collect(
                            matching.row_mut(target_row),
                            self.simulators.row(target.index()),
                            self.entered.row(post.label.index()),
                            |word| rows_of_word(post.label, word),
                        );
                    }

                    bits::intersect(&mut row, matching.row(target_row));
                }
            }

            let simulators = self.simulators.row_mut(state.index());
            if row == simulators {
                continue;
            }

            simulators.copy_from_slice(&row);
            self.versions[state] = has_other_simulator(&row, state).then(|| {
                version
                    .checked_add(1)
                    .expect("a row changes at most once per state")
            });

            for &source in sources.get(state.index()) {
                if self.versions[source].is_some() {
                    to_check.insert(positions[source]);
                }
            }
        }

        BinaryRelation::from_rows(states, self.simulators)
    }
}

/// The greatest simulation within `initial`.
pub(crate) fn simulation(lts: &Lts, initial: &PartitionRelation) -> BinaryRelation {
    let states = lts.num_states();
    let labels = lts.num_labels();

    let mut entered = BitMatrix::new(labels, states);

    for state in lts.states() {
        for post in lts.posts(state) {
            let entered = entered.row_mut(post.label.index());
            for target in post.targets {
                bits::insert(entered, target.index());
            }
        }
    }

    let num_targets = entered
        .words()
        .iter()
        .map(|word| word.count_ones() as usize)
        .sum();

    let rows = Rows::new(lts, initial, entered);

    let num_all_rows = labels * states;
    if num_all_rows * rows.simulators.words_per_row() <= MAX_PREDECESSOR_WORDS
        || num_all_rows <= MAX_PREDECESSOR_ROWS_PER_TARGET * num_targets
    {
        return rows.refine(num_all_rows, |label, word| {
            let first = label.index() * states + word * WORD_BITS;
            move |bit| first + bit
        });
    }

    // The rows of the states in one word of `entered` follow each other, so a row is found by the first one of the word
    // and the rank of the state in the word.
    let mut ranked_words = vec![(0, [0; WORD_BITS]); rows.entered.words().len()];
    let mut next_row = 0;

    for (&word, (first, ranks)) in rows.entered.words().iter().zip(&mut ranked_words) {
        *first = next_row;
        for (rank, bit) in (0_u8..).zip(bits::ones(word)) {
            ranks[bit] = rank;
        }

        next_row += word.count_ones() as usize;
    }

    let words_per_row = rows.entered.words_per_row();

    rows.refine(num_targets, |label, word| {
        let (first, ranks) = &ranked_words[label.index() * words_per_row + word];
        move |bit| first + usize::from(ranks[bit])
    })
}

/// Whether `row` holds another state than `state`.
fn has_other_simulator(row: &[u64], state: State) -> bool {
    let own_word = state.index() / WORD_BITS;
    let own_bit = 1 << (state.index() % WORD_BITS);

    row.iter()
        .enumerate()
        .any(|(index, &word)| word != if index == own_word { own_bit } else { 0 })
}
