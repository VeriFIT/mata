//! A fast test that rules out most pairs of states of a simulation.
//!
//! Every state has a key and a few numbers that can only be larger, or only be smaller, for a state that simulates it.
//! Such a state has all accepted words and all runs of the first one.

use std::array;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::hash::{BuildHasher, Hash};
use std::iter;

use mata_types::collections::bits::{self, BitMatrix};
use mata_types::collections::slices::Buckets;
use mata_types::{Distances, State};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};
use rustc_hash::FxBuildHasher;

use crate::lts::{Label, Lts};

const NUM_WORDS: usize = 8;
const NUM_BITS: usize = NUM_WORDS * bits::WORD_BITS;

/// The first weight is for the way to a final state, the others for the ways to the rarest labels.
const NUM_WEIGHTS: usize = 5;

/// The most targets, for every ten states, in which the parts of a new formula hold together.
const MAX_TARGETS_OF_TEN_STATES: u64 = 7;

/// The share of all states.
const ALL: u64 = 1 << 16;

/// The number of random choices of the formulas of a word that hold in the final states.
const NUM_OF_FINALS: usize = 16;

/// The most rows that are intersected. A few leave only few targets.
const MAX_ROWS: usize = 8;

/// A set of bits, of which a state that simulates another one has at least the same ones.
///
/// The sets are the smallest ones in which a final state has certain bits and every state has, for each transition,
/// those that the map of the label makes of the bits of the target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Fingerprint([u64; NUM_WORDS]);

impl Fingerprint {
    fn of_final_state() -> Fingerprint {
        Fingerprint(array::from_fn(|word| 1 << (7 * word)))
    }

    #[inline]
    fn is_within(&self, other: &Fingerprint) -> bool {
        self.0
            .iter()
            .zip(&other.0)
            .all(|(word, other)| word & !other == 0)
    }

    /// Adds the bits of `other` and returns whether some of them are new.
    #[inline]
    fn unite(&mut self, other: &Fingerprint) -> bool {
        let old = *self;
        bits::unite(&mut self.0, &other.0);

        *self != old
    }

    fn num_bits(&self) -> u64 {
        self.0.iter().map(|word| u64::from(word.count_ones())).sum()
    }

    /// The positions of the bits as a row.
    #[inline]
    fn as_row(&self) -> &[u64] {
        &self.0
    }
}

/// Random formulas in place of fingerprints that have nearly all bits.
///
/// A formula holds in the final states or in none, and in every state with a transition under a certain label to a
/// state in which some other formulas hold together. Without a negation it also holds in every state that simulates one
/// in which it holds. The number of the other formulas is chosen so that each formula holds in about half of the
/// states, however many transitions the states have. The single bits of a fingerprint hold in nearly all of them if
/// these are many.
struct Formulas {
    rng: Xoshiro256PlusPlus,
    /// The average share of the states in which a formula of each word holds, where [`ALL`] stands for all of them.
    shares: [u64; NUM_WORDS],
}

impl Formulas {
    /// Starts with formulas that hold in all states or in none.
    fn start(fingerprints: &mut [Fingerprint]) -> Formulas {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);
        let words = array::from_fn(|_| rng.random::<u64>());
        fingerprints.fill(Fingerprint(words));

        Formulas {
            rng,
            shares: words.map(|word| share(u64::from(word.count_ones()), 1)),
        }
    }

    /// Replaces the formulas of every word by larger ones, which are made of those of the words before it.
    fn grow(&mut self, lts: &Lts, finals: &[State], fingerprints: &mut [Fingerprint]) {
        for word in 0..NUM_WORDS {
            let parts = self.parts(word, lts);
            let rotations = iter::repeat_with(|| self.rng.random::<[u8; NUM_WORDS]>())
                .take(lts.num_labels())
                .collect::<Vec<_>>();

            for state in lts.states() {
                let mut holding = 0;

                for post in lts.posts(state) {
                    for &target in post.targets {
                        let words = &fingerprints[target].0;
                        let parts = parts.iter().zip(rotations[post.label]);

                        holding |= parts.fold(u64::MAX, |all, (&part, rotation)| {
                            all & words[part].rotate_left(u32::from(rotation))
                        });
                    }
                }

                fingerprints[state].0[word] = holding;
            }

            let of_finals = iter::repeat_with(|| 1 << self.rng.random_range(0..u64::BITS))
                .take(NUM_OF_FINALS)
                .fold(0, |all, bit: u64| all | bit);

            for &state in finals {
                fingerprints[state].0[word] |= of_finals;
            }

            let words = fingerprints.iter().map(|fingerprint| fingerprint.0[word]);
            let num_holding = words.map(|word| u64::from(word.count_ones())).sum::<u64>();
            self.shares[word] = share(num_holding, lts.num_states());
        }
    }

    /// The words whose formulas are the parts of the new ones of `word`, the latest ones first. There are as many as it
    /// takes to have only a few targets in which all parts hold.
    fn parts(&self, word: usize, lts: &Lts) -> Vec<usize> {
        let max_targets = lts.num_states() as u64 * MAX_TARGETS_OF_TEN_STATES / 10;
        let mut num_targets = lts.num_transitions() as u64;
        let mut parts = Vec::with_capacity(NUM_WORDS - 1);

        for distance in 1..NUM_WORDS {
            let part = (word + NUM_WORDS - distance) % NUM_WORDS;
            parts.push(part);
            num_targets = num_targets * self.shares[part] / ALL;

            if num_targets <= max_targets {
                break;
            }
        }

        parts
    }
}

/// What bounds the states that can simulate each state.
pub(super) struct Bounds<'a, K> {
    lts: &'a Lts,
    finals: &'a [State],
    keys: &'a [K],
    /// The source and the label of the transitions into each state.
    incoming: Buckets<(State, Label)>,
    /// The length of a shortest accepted word of each state.
    lengths: &'a Distances,
    fingerprints: Vec<Fingerprint>,
    /// The least weights of the ways from each state. They take longer and are left out if the rest is enough.
    weights: Option<Vec<[u64; NUM_WEIGHTS]>>,
    /// What the fingerprints stand for after they were replaced.
    formulas: Option<Formulas>,
}

impl<'a, K: PartialOrd + Hash> Bounds<'a, K> {
    pub(super) fn new(
        lts: &'a Lts,
        finals: &'a [State],
        keys: &'a [K],
        lengths: &'a Distances,
    ) -> Bounds<'a, K> {
        let incoming = incoming(lts);
        let fingerprints = fingerprints(lts, &incoming, finals, lengths);

        Bounds {
            lts,
            finals,
            keys,
            incoming,
            lengths,
            fingerprints,
            weights: None,
            formulas: None,
        }
    }

    /// Compares also weights from now on, which tell more states apart, above all those of large cycles.
    pub(super) fn add_weights(&mut self) {
        let mut num_posts = vec![0; self.lts.num_labels()];

        for state in self.lts.states() {
            for &label in self.lts.labels(state) {
                num_posts[label] += 1;
            }
        }

        let mut labels = (0..num_posts.len()).map(Label::from).collect::<Vec<_>>();
        labels.sort_by_key(|&label| num_posts[label]);

        let with_label = |&label: &Label| {
            let states = self.lts.states();

            states
                .filter(|&state| self.lts.labels(state).binary_search(&label).is_ok())
                .collect::<Vec<_>>()
        };

        let goals = iter::once(self.finals.to_vec()).chain(labels.iter().map(with_label));
        let mut weights = vec![[u64::MAX; NUM_WEIGHTS]; self.keys.len()];
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for (index, goals) in goals.take(NUM_WEIGHTS).enumerate() {
            // Weights of about the same size do not hide long ways behind cheap labels. The sums fit into 64 bits.
            let of_labels = num_posts
                .iter()
                .map(|_| rng.random_range(1 << 20..1 << 21))
                .collect::<Vec<_>>();

            let least = least_weights(&self.incoming, goals, &of_labels);

            for (weights, weight) in weights.iter_mut().zip(least) {
                weights[index] = weight;
            }
        }

        self.weights = Some(weights);
    }

    /// Whether the states have nearly all bits that some state has, so that the bits tell few states apart.
    pub(super) fn is_full(&self) -> bool {
        let mut all = Fingerprint::default();
        let mut num_bits = 0;

        for fingerprint in &self.fingerprints {
            all.unite(fingerprint);
            num_bits += fingerprint.num_bits();
        }

        8 * num_bits >= 7 * all.num_bits() * self.fingerprints.len() as u64
    }

    /// Replaces the fingerprints by random formulas, which tell more states apart if the fingerprints are full. Every
    /// further call makes larger formulas of the last ones.
    pub(super) fn grow_formulas(&mut self) {
        let formulas = self
            .formulas
            .get_or_insert_with(|| Formulas::start(&mut self.fingerprints));

        formulas.grow(self.lts, self.finals, &mut self.fingerprints);
    }

    /// Whether nothing speaks against a simulation of `simulated` by `simulating`.
    #[inline]
    pub(super) fn may_simulate(&self, simulating: State, simulated: State) -> bool {
        let lengths = self.lengths.as_slice();

        lengths[simulating] <= lengths[simulated]
            && self.fingerprints[simulated].is_within(&self.fingerprints[simulating])
            && self.weights.as_ref().is_none_or(|weights| {
                let mut weights = iter::zip(&weights[simulating], &weights[simulated]);
                weights.all(|(simulating, simulated)| simulating <= simulated)
            })
            && self.keys[simulated] <= self.keys[simulating]
    }

    /// A number that is the same for states that simulate each other.
    fn hash_of(&self, state: State) -> u64 {
        FxBuildHasher.hash_one((
            &self.keys[state],
            self.lengths.as_slice()[state],
            self.fingerprints[state],
            self.weights.as_ref().map(|weights| weights[state]),
        ))
    }

    #[inline]
    pub(super) fn fingerprint(&self, state: State) -> &Fingerprint {
        &self.fingerprints[state]
    }
}

fn incoming(lts: &Lts) -> Buckets<(State, Label)> {
    let incoming = lts.states().flat_map(|source| {
        lts.posts(source).flat_map(move |post| {
            let targets = post.targets.iter();
            targets.map(move |target| (target.index(), (source, post.label)))
        })
    });

    Buckets::from_items(lts.num_states(), incoming)
}

/// Maps the bits of the target of a transition to those of its source, where more bits give more bits. Every word is
/// rotated, loses some bits and gets another one.
struct LabelMap {
    rotations: [u32; NUM_WORDS],
    masks: [u64; NUM_WORDS],
    new_bits: [u64; NUM_WORDS],
}

impl LabelMap {
    fn random(rng: &mut Xoshiro256PlusPlus) -> LabelMap {
        LabelMap {
            rotations: array::from_fn(|_| rng.random_range(0..u64::BITS)),
            // The later words lose fewer bits, so that they keep those of more distant states.
            masks: array::from_fn(|word| {
                (0..=word / 2).fold(0, |mask, _| mask | rng.random::<u64>())
            }),
            new_bits: array::from_fn(|_| 1 << rng.random_range(0..u64::BITS)),
        }
    }

    #[inline]
    fn image(&self, fingerprint: &Fingerprint) -> Fingerprint {
        Fingerprint(array::from_fn(|word| {
            let rotated = fingerprint.0[word].rotate_left(self.rotations[word]);
            rotated & self.masks[word] | self.new_bits[word]
        }))
    }
}

fn fingerprints(
    lts: &Lts,
    incoming: &Buckets<(State, Label)>,
    finals: &[State],
    lengths: &Distances,
) -> Vec<Fingerprint> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let maps = (0..lts.num_labels())
        .map(|_| LabelMap::random(&mut rng))
        .collect::<Vec<_>>();

    let mut fingerprints = vec![Fingerprint::default(); lts.num_states()];

    for &state in finals {
        fingerprints[state] = Fingerprint::of_final_state();
    }

    // Most targets come before their sources, so that few states change again. States without an accepted word come
    // first, since only such states follow them.
    let mut changed = lts.states().collect::<Vec<_>>();
    changed.sort_by_key(|&state| lengths.get(state));
    let mut is_changed = vec![true; changed.len()];
    let mut changed_next = Vec::new();

    while !changed.is_empty() {
        for target in changed.drain(..) {
            is_changed[target] = false;
            let fingerprint = fingerprints[target];

            for &(source, label) in incoming.get(target.index()) {
                let image = maps[label].image(&fingerprint);

                if fingerprints[source].unite(&image) && !is_changed[source] {
                    is_changed[source] = true;
                    changed_next.push(source);
                }
            }
        }

        (changed, changed_next) = (changed_next, changed);
    }

    fingerprints
}

/// The least weight of a way from each state to one of `goals`, the largest number if there is none.
fn least_weights(
    incoming: &Buckets<(State, Label)>,
    goals: Vec<State>,
    of_labels: &[u64],
) -> Vec<u64> {
    let mut least = vec![u64::MAX; incoming.num_buckets()];

    for &goal in &goals {
        least[goal] = 0;
    }

    let mut heap: BinaryHeap<_> = goals.into_iter().map(|goal| Reverse((0, goal))).collect();

    while let Some(Reverse((weight, target))) = heap.pop() {
        if weight != least[target] {
            continue;
        }

        for &(source, label) in incoming.get(target.index()) {
            let through = weight + of_labels[label];

            if through < least[source] {
                least[source] = through;
                heap.push(Reverse((through, source)));
            }
        }
    }

    least
}

/// The share of the states in which a formula of a word holds, if `num_holding` bits of the words of all states are
/// set.
fn share(num_holding: u64, num_states: usize) -> u64 {
    num_holding * (ALL / u64::from(u64::BITS)) / num_states as u64
}

/// The states by their hashes, which are the same for those that simulate each other.
pub(super) struct Groups {
    states: Vec<(u64, State)>,
}

impl Groups {
    pub(super) fn new<K: PartialOrd + Hash>(lts: &Lts, bounds: &Bounds<'_, K>) -> Groups {
        let states = lts.states().map(|state| (bounds.hash_of(state), state));
        let mut states = states.collect::<Vec<_>>();
        states.sort_unstable();

        Groups { states }
    }

    /// The groups of several states, each in ascending order.
    pub(super) fn iter(&self) -> impl Iterator<Item = impl Iterator<Item = State> + Clone> {
        self.states
            .chunk_by(|a, b| a.0 == b.0)
            .filter(|group| group.len() > 1)
            .map(|group| group.iter().map(|&(_, state)| state))
    }

    /// The number of pairs of states of the same group.
    pub(super) fn num_pairs(&self) -> u64 {
        self.iter().map(|group| (group.count() as u64).pow(2)).sum()
    }
}

/// The targets of a post with many of them, by the bits of their fingerprints, to find those with all bits of a state.
pub(super) struct WidePost {
    num_targets: usize,
    /// Row `b` holds the positions of the targets with bit `b`.
    rows: BitMatrix,
    /// The rows without all targets, the smallest first.
    useful_rows: Vec<usize>,
}

impl WidePost {
    pub(super) fn new<K: PartialOrd + Hash>(targets: &[State], bounds: &Bounds<'_, K>) -> WidePost {
        let mut rows = BitMatrix::new(NUM_BITS, targets.len());

        for (position, &target) in targets.iter().enumerate() {
            for bit in bits::ones_of_row(bounds.fingerprint(target).as_row()) {
                rows.insert(bit, position);
            }
        }

        let mut sizes = (0..NUM_BITS)
            .map(|row| (bits::ones_of_row(rows.row(row)).count(), row))
            .filter(|&(size, _)| size < targets.len())
            .collect::<Vec<_>>();

        sizes.sort_unstable();

        WidePost {
            num_targets: targets.len(),
            rows,
            useful_rows: sizes.into_iter().map(|(_, row)| row).collect(),
        }
    }

    /// Sets `positions` to those of the targets that have some of the bits of `fingerprint`, and maybe all of them.
    /// Returns the number of words that this reads and writes.
    pub(super) fn find(&self, fingerprint: &Fingerprint, positions: &mut Vec<u64>) -> usize {
        positions.clear();
        positions.resize(self.rows.words_per_row(), u64::MAX);

        if let Some(last) = positions.last_mut() {
            *last = bits::last_word_mask(self.num_targets);
        }

        let rows = self
            .useful_rows
            .iter()
            .filter(|&&row| bits::is_set(fingerprint.as_row(), row))
            .take(MAX_ROWS);

        let mut num_words = positions.len();

        for &row in rows {
            bits::intersect(positions, self.rows.row(row));
            num_words += positions.len();
        }

        num_words
    }
}
