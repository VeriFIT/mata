//! Random automata.

use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::{SliceRandom, index};
use rand::{RngExt, SeedableRng};
use rustc_hash::FxHashSet;

use crate::{Nfa, State, Symbol};

/// The size of a random automaton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RandomShape {
    /// The number of states.
    pub num_states: usize,
    /// The number of symbols, which are numbered from 0.
    pub num_symbols: usize,
    /// The number of transitions with each symbol. If there cannot be so many, there are transitions between all
    /// states.
    pub num_transitions: usize,
    /// The number of final states, one of which is always the initial state. If there are fewer states, all are final.
    pub num_finals: usize,
}

impl Nfa {
    /// A random automaton of the model by Tabakov and Vardi, with the initial state 0.
    ///
    /// The same seed gives the same automaton, but maybe another one in a later version of this crate.
    ///
    /// ```
    /// use mata_core::nfa::RandomShape;
    /// use mata_core::Nfa;
    ///
    /// let shape = RandomShape {
    ///     num_states: 100,
    ///     num_symbols: 2,
    ///     num_transitions: 150,
    ///     num_finals: 10,
    /// };
    /// let nfa = Nfa::random(shape, 42);
    ///
    /// assert_eq!(nfa.num_states(), 100);
    /// assert_eq!(nfa.delta.num_transitions(), 300);
    /// assert_eq!(nfa.finals.len(), 10);
    /// ```
    ///
    /// If a symbol has a transition for more than about a tenth of all pairs of states, the choice takes memory for all
    /// of the pairs.
    ///
    /// # Panics
    ///
    /// If there are more states or symbols than numbers for them.
    #[must_use]
    pub fn random(shape: RandomShape, seed: u32) -> Nfa {
        let num_states = shape.num_states;
        let mut nfa = Nfa::with_states(num_states);
        let mut states = nfa.states().collect::<Vec<_>>();

        let [initial, others @ ..] = states.as_mut_slice() else {
            return nfa;
        };

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed.into());
        others.shuffle(&mut rng);
        nfa.initial.insert(*initial);
        nfa.finals.insert(*initial);
        nfa.finals.extend(states.into_iter().take(shape.num_finals));

        // A transition is a cell of a matrix with a row for each source and a column for each target.
        let row_len = num_states as u64;
        let num_cells = row_len.saturating_mul(row_len);

        for symbol in 0..shape.num_symbols {
            let symbol =
                Symbol::new(u32::try_from(symbol).expect("the symbols have 32-bit numbers"));

            for cell in sample(&mut rng, num_cells, shape.num_transitions) {
                let [source, target] = [cell / row_len, cell % row_len].map(|number| {
                    let index = usize::try_from(number).expect("a state has an index");
                    State::from_index(index)
                });

                nfa.delta.insert(source, symbol, target);
            }
        }

        nfa
    }
}

/// Different numbers below `end`, sorted, but no more than there are. They are the same for every width of `usize`.
fn sample(rng: &mut Xoshiro256PlusPlus, end: u64, amount: usize) -> Vec<u64> {
    let amount = usize::try_from(end).map_or(amount, |end| amount.min(end));

    let mut numbers = if let Ok(end) = u32::try_from(end) {
        index::sample(rng, end as usize, amount)
            .into_iter()
            .map(|number| number as u64)
            .collect::<Vec<_>>()
    } else {
        // The function of the library takes no larger `end` where `usize` has 32 bits.
        let mut numbers = FxHashSet::default();

        while numbers.len() < amount {
            numbers.insert(rng.random_range(0..end));
        }

        numbers.into_iter().collect()
    };

    numbers.sort_unstable();

    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_and_seeds() {
        // The pairs of the last automaton are too many for numbers of 32 bits.
        for (num_states, num_symbols, num_transitions, num_finals) in
            [(12, 1, 2, 4), (100, 3, 500, 30), (70_000, 2, 1000, 5)]
        {
            let shape = RandomShape {
                num_states,
                num_symbols,
                num_transitions,
                num_finals,
            };
            let nfa = Nfa::random(shape, 1);

            assert_eq!(nfa.num_states(), num_states);
            assert_eq!(*nfa.initial, [State::from(0)]);
            assert_eq!(nfa.finals.len(), num_finals);
            assert!(nfa.finals.contains(0));

            for symbol in 0..num_symbols {
                let symbol = Symbol::new(u32::try_from(symbol).unwrap());
                let transitions = nfa.delta.transitions();
                let with_symbol = transitions.filter(|transition| transition.symbol == symbol);
                assert_eq!(with_symbol.count(), num_transitions);
            }

            assert!(nfa.is_identical(&Nfa::random(shape, 1)));
            assert!(!nfa.is_identical(&Nfa::random(shape, 2)));
        }
    }

    /// The numbers do not depend on the width of `usize`.
    #[test]
    fn known_samples() {
        for (end, expected) in [
            (100, [9, 73, 74, 78]),
            (
                70_000 * 70_000,
                [490_739_427, 3_656_462_666, 3_660_813_109, 3_976_899_578],
            ),
        ] {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
            assert_eq!(sample(&mut rng, end, 4), expected);
        }

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        assert_eq!(sample(&mut rng, 5, 100), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn small_and_full_automata() {
        let shape = RandomShape {
            num_states: 9,
            num_symbols: 2,
            num_transitions: 1000,
            num_finals: 1000,
        };
        let no_states = RandomShape {
            num_states: 0,
            ..shape
        };

        assert!(Nfa::random(no_states, 1).is_identical(&Nfa::new()));

        let nfa = Nfa::random(shape, 1);
        assert_eq!(nfa.delta.num_transitions(), 2 * 9 * 9);
        assert_eq!(nfa.finals.len(), 9);

        // The initial state is always final.
        let nfa = Nfa::random(
            RandomShape {
                num_finals: 0,
                ..shape
            },
            1,
        );
        assert_eq!(nfa.finals.len(), 1);
    }
}
