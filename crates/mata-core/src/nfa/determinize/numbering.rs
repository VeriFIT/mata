//! The numbers of the states inside a construction.
//!
//! The first numbers of the states follow the order in which they are met. Once there are many macrostates, a sample of
//! them shows which states are frequent. With small numbers for the frequent states, the macrostates have fewer chunks
//! and are cut into fewer patterns, which is most of the work for them.

use std::cmp::Reverse;

use mata_types::collections::bits::{self, WORD_BITS};
use mata_types::collections::slices::Slices;
use mata_types::ids::OptionalState;

use crate::nfa::chunk::{Chunk, Collector, intersects};
use crate::{Nfa, SparseSet, State};

/// The number of a state inside a construction.
type Number = State;

/// The states of an automaton by the numbers that they have inside a construction.
///
/// A state gets the next number when the construction first meets it. So states that occur together have close numbers,
/// and their sets few chunks.
#[derive(Clone, Debug)]
pub(super) struct Numbering<'a> {
    finals: &'a SparseSet,
    /// The number of each state that has one.
    number_of: Vec<OptionalState>,
    /// The state with each number.
    states: Vec<State>,
    /// A bit for each number, set for the final states.
    is_final: Vec<u64>,
}

impl<'a> Numbering<'a> {
    /// No state has a number yet.
    pub(super) fn new(nfa: &'a Nfa) -> Numbering<'a> {
        Numbering {
            finals: &nfa.finals,
            number_of: vec![OptionalState::NONE; nfa.num_states()],
            states: Vec::new(),
            is_final: vec![0; nfa.num_states().div_ceil(WORD_BITS)],
        }
    }

    /// Every state is its own number.
    pub(super) fn identity(nfa: &'a Nfa) -> Numbering<'a> {
        let mut numbering = Numbering::new(nfa);

        for state in nfa.states() {
            numbering.number(state);
        }

        numbering
    }

    /// The number of a state, which gets one if it has none yet.
    #[inline]
    pub(super) fn number(&mut self, state: State) -> Number {
        match self.number_of[state].get() {
            Some(number) => number,
            None => self.add(state),
        }
    }

    fn add(&mut self, state: State) -> Number {
        let number = Number::from_index(self.states.len());
        self.number_of[state] = number.into();
        self.states.push(state);

        if self.finals.contains(state) {
            bits::insert(&mut self.is_final, number.index());
        }

        number
    }

    /// Whether a set of numbers has the one of a final state.
    #[inline]
    pub(super) fn is_final(&self, numbers: &[Chunk]) -> bool {
        intersects(numbers, &self.is_final)
    }

    /// The state with each number.
    pub(super) fn states(&self) -> &[State] {
        &self.states
    }

    pub(super) fn into_states(self) -> Vec<State> {
        self.states
    }

    /// Gives the number `i` to the state that has the number `order[i]`.
    pub(super) fn permute(&mut self, order: &[Number]) {
        let states = order
            .iter()
            .map(|number| self.states[*number])
            .collect::<Vec<_>>();

        self.states.clear();
        self.is_final.fill(0);

        for state in states {
            self.add(state);
        }
    }
}

/// The set of states with the given numbers, sorted, where `states` has the state with each number.
pub(super) fn states_with(numbers: &[Chunk], states: &[State]) -> Vec<State> {
    let mut set = numbers
        .iter()
        .flat_map(|chunk| chunk.states())
        .map(|number| states[number])
        .collect::<Vec<_>>();

    set.sort_unstable();

    set
}

/// New numbers for all states that have one.
#[derive(Clone, Debug)]
pub(super) struct Permutation {
    /// The old number of each new one.
    old: Vec<Number>,
    /// The new number of each old one.
    new: Vec<Number>,
}

impl Permutation {
    /// The numbers in `order` become 0, 1, 2 and so on, and the others up to `len` follow.
    fn new(mut order: Vec<Number>, len: usize) -> Permutation {
        let mut is_listed = vec![false; len];

        for number in &order {
            is_listed[*number] = true;
        }

        order.extend(Number::first(len).filter(|number| !is_listed[*number]));
        let mut new = vec![Number::default(); len];

        for (index, number) in Number::first(len).zip(&order) {
            new[*number] = index;
        }

        Permutation { old: order, new }
    }

    /// The old numbers in the order of the new ones.
    pub(super) fn order(&self) -> &[Number] {
        &self.old
    }

    /// The new numbers of the states in a set, in no particular order.
    pub(super) fn apply(&self, states: &[Chunk]) -> impl Iterator<Item = usize> {
        states
            .iter()
            .flat_map(|chunk| chunk.states())
            .map(|state| self.new[state].index())
    }
}

/// What the construction has done so far.
#[derive(Clone, Copy, Debug)]
pub(super) struct Progress<'a> {
    pub(super) macrostates: &'a Slices<Chunk>,
    /// The number of macrostates whose transitions are there.
    pub(super) num_expanded: usize,
    /// The number of these transitions.
    pub(super) num_moves: usize,
    pub(super) block_size: u32,
    /// The number of states that have a number.
    pub(super) num_numbers: usize,
}

impl Progress<'_> {
    const SAMPLE_SIZE: usize = 1024;

    /// Numbers that save a good part of the estimated work, if there are any.
    pub(super) fn better_numbers(self) -> Option<Permutation> {
        let stride = (self.macrostates.num_slices() / Self::SAMPLE_SIZE).max(1);

        // A few macrostates often show already that the numbers are good enough.
        self.numbers_that_save(4 * stride, 10)?;

        self.numbers_that_save(stride, 8)
    }

    /// Numbers by the frequency of the states in every `stride`-th macrostate, if they save at least the given fraction
    /// of the estimated work.
    fn numbers_that_save(&self, stride: usize, denominator: usize) -> Option<Permutation> {
        let sample = Sample {
            macrostates: self.macrostates,
            stride,
            block_size: self.block_size,
        };

        let fixed_cost = sample.fixed_cost(self);
        let cost = fixed_cost + sample.cost();
        let is_enough =
            |new_cost| denominator * (fixed_cost + new_cost) <= (denominator - 1) * cost;

        if !is_enough(sample.least_cost()) {
            return None;
        }

        let permutation = Permutation::new(sample.by_frequency(self.num_numbers), self.num_numbers);

        is_enough(sample.cost_with(&permutation)).then_some(permutation)
    }
}

/// Every `stride`-th macrostate, for estimates of the work for all of them.
///
/// The cost of a macrostate is the number of its chunks and of the patterns that it is cut into.
#[derive(Clone, Copy, Debug)]
struct Sample<'a> {
    macrostates: &'a Slices<Chunk>,
    stride: usize,
    block_size: u32,
}

impl Sample<'_> {
    fn iter(&self) -> impl ExactSizeIterator<Item = &[Chunk]> {
        (0..self.macrostates.num_slices())
            .step_by(self.stride)
            .map(|index| self.macrostates.get(index))
    }

    /// The part of the work that does not depend on the numbers.
    fn fixed_cost(&self, progress: &Progress<'_>) -> usize {
        const PER_MACROSTATE: usize = 6;
        const MOVES_PER_UNIT: usize = 4;

        let num_sets = self.iter().len();

        num_sets * PER_MACROSTATE
            + progress.num_moves * num_sets / (MOVES_PER_UNIT * progress.num_expanded.max(1))
    }

    /// The cost with the present numbers.
    fn cost(&self) -> usize {
        self.iter()
            .flatten()
            .map(|chunk| 1 + chunk.patterns(self.block_size).count())
            .sum()
    }

    /// The cost with new numbers.
    fn cost_with(&self, permutation: &Permutation) -> usize {
        let mut blocks = Collector::new(permutation.new.len());
        let mut cost = 0;

        for states in self.iter() {
            for state in permutation.apply(states) {
                // A bit for the whole block.
                blocks.add(Chunk {
                    bits: 1 << (state % WORD_BITS / self.block_size as usize),
                    word: state / WORD_BITS,
                });
            }

            blocks.drain(|chunk| cost += 1 + chunk.len());
        }

        cost
    }

    /// What no numbers can get below.
    fn least_cost(&self) -> usize {
        self.iter()
            .map(|states| states.iter().map(|chunk| chunk.len()).sum::<usize>())
            .map(|len| len.div_ceil(WORD_BITS) + len.div_ceil(self.block_size as usize))
            .sum()
    }

    /// The states of the sample, the most frequent ones first and those that are equally frequent as they come.
    fn by_frequency(&self, num_numbers: usize) -> Vec<State> {
        let mut frequencies = vec![0_u32; num_numbers];
        let mut order = Vec::new();

        for state in self.iter().flatten().flat_map(|chunk| chunk.states()) {
            if frequencies[state] == 0 {
                order.push(State::from_index(state));
            }

            frequencies[state] += 1;
        }

        order.sort_by_key(|state| Reverse(frequencies[*state]));

        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(macrostates: &Slices<Chunk>, num_numbers: usize) -> Progress<'_> {
        Progress {
            macrostates,
            num_expanded: 1,
            num_moves: 2,
            block_size: 8,
            num_numbers,
        }
    }

    /// Macrostates with the given states.
    fn macrostates(sets: impl IntoIterator<Item = Vec<usize>>) -> Slices<Chunk> {
        sets.into_iter()
            .map(|states| states.into_iter().map(Chunk::of))
            .collect()
    }

    #[test]
    fn scattered_states() {
        // All macrostates have states from the same eight words.
        let sets = macrostates((0..256_usize).map(|set| {
            (0..8)
                .filter(|bit| set >> bit & 1 != 0)
                .map(|bit| 64 * bit + 5)
                .collect()
        }));

        let permutation = progress(&sets, 600).better_numbers().unwrap();
        let mut first = permutation.order()[..8].to_vec();
        first.sort_unstable();
        assert!(
            first
                .iter()
                .map(|state| state.index())
                .eq((0..8).map(|bit| 64 * bit + 5))
        );

        let mut all = permutation.order().to_vec();
        all.sort_unstable();
        assert!(all.iter().map(|state| state.index()).eq(0..600));

        for (number, state) in permutation.order().iter().enumerate() {
            assert!(permutation.apply(&[Chunk::of(state.index())]).eq([number]));
        }
    }

    #[test]
    fn good_numbers() {
        let sets = macrostates((0..256).map(|set| vec![set % 8, 64 + set / 32]));
        assert!(progress(&sets, 128).better_numbers().is_none());
    }

    #[test]
    fn frequent_states() {
        let sets = macrostates([vec![70, 200], vec![3, 200], vec![3, 130, 200], vec![70]]);
        let sample = Sample {
            macrostates: &sets,
            stride: 1,
            block_size: 8,
        };

        let expected = [200, 70, 3, 130].map(State::from);
        assert_eq!(sample.by_frequency(201), expected);

        // A chunk and a pattern for each state.
        assert_eq!(sample.cost(), 16);
        assert_eq!(sample.least_cost(), 8);
        assert_eq!(
            sample.cost_with(&Permutation::new(expected.to_vec(), 201)),
            8
        );
    }
}
