//! Forward simulations of small and random systems.

use std::cmp::Ordering;

use mata_simulation::{BinaryRelation, Lts, PartitionRelation, Relation, Simulation};
use mata_types::{State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

/// A set of flags, ordered by inclusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Flags(u8);

impl PartialOrd for Flags {
    fn partial_cmp(&self, other: &Flags) -> Option<Ordering> {
        let common = self.0 & other.0;

        match (common == self.0, common == other.0) {
            (true, true) => Some(Ordering::Equal),
            (true, false) => Some(Ordering::Less),
            (false, true) => Some(Ordering::Greater),
            (false, false) => None,
        }
    }
}

/// A system with a key of each state.
struct System {
    keys: Vec<Flags>,
    transitions: Vec<(usize, u32, usize)>,
}

impl System {
    fn new(num_states: usize, finals: &[usize], transitions: &[(usize, char, usize)]) -> System {
        System {
            keys: (0..num_states)
                .map(|state| Flags(u8::from(finals.contains(&state))))
                .collect(),
            transitions: transitions
                .iter()
                .map(|&(source, symbol, target)| (source, u32::from(symbol), target))
                .collect(),
        }
    }

    fn random(
        rng: &mut Xoshiro256PlusPlus,
        num_states: usize,
        num_labels: u32,
        degree: f64,
    ) -> System {
        let max_flags = *[0, 1, 3, 7].choose(rng).unwrap();
        let mut transitions = Vec::new();

        for source in 0..num_states {
            // Every other state copies the transitions of a state before it, but for a few.
            if source > 0 && rng.random_ratio(1, 2) {
                let copied = rng.random_range(0..source);
                let kept: Vec<_> = transitions
                    .iter()
                    .filter(|&&(other, _, _)| other == copied)
                    .map(|&(_, label, target)| (source, label, target))
                    .filter(|_| rng.random_ratio(7, 8))
                    .collect();

                transitions.extend(kept);
            }

            while rng.random_bool(degree / (degree + 1.0)) {
                transitions.push((
                    source,
                    rng.random_range(0..num_labels) * 5,
                    rng.random_range(0..num_states),
                ));
            }
        }

        System {
            keys: (0..num_states)
                .map(|_| Flags(rng.random_range(0..=max_flags)))
                .collect(),
            transitions,
        }
    }

    fn num_states(&self) -> usize {
        self.keys.len()
    }

    fn lts(&self) -> Lts {
        let transitions = self.transitions.iter().map(|&(source, label, target)| {
            (
                State::new(source).unwrap(),
                Symbol::new(label),
                State::new(target).unwrap(),
            )
        });

        Lts::new(self.num_states(), transitions)
    }

    fn simulation(&self) -> Simulation {
        self.lts().simulation(|state| self.keys[state])
    }

    fn block_simulation(&self) -> PartitionRelation {
        self.lts().block_simulation(|state| self.keys[state])
    }

    /// The simulation by its definition, where pairs are removed until every transition of the simulated state has a
    /// match.
    fn reference(&self) -> Vec<Vec<bool>> {
        let states = 0..self.num_states();
        let mut simulates: Vec<Vec<bool>> = states
            .clone()
            .map(|p| {
                states
                    .clone()
                    .map(|q| self.keys[p] <= self.keys[q])
                    .collect()
            })
            .collect();

        let mut posts = vec![Vec::new(); self.num_states()];
        for &(source, label, target) in &self.transitions {
            posts[source].push((label, target));
        }

        loop {
            let mut has_changed = false;

            for p in states.clone() {
                for q in states.clone() {
                    let is_matched = |&(label, target): &(u32, usize)| {
                        posts[q].iter().any(|&(other_label, other)| {
                            label == other_label && simulates[target][other]
                        })
                    };
                    if simulates[p][q] && !posts[p].iter().all(is_matched) {
                        simulates[p][q] = false;
                        has_changed = true;
                    }
                }
            }

            if !has_changed {
                return simulates;
            }
        }
    }
}

fn rows(relation: &impl Relation) -> Vec<Vec<bool>> {
    (0..relation.num_elements())
        .map(|row| {
            (0..relation.num_elements())
                .map(|column| relation.get(row, column))
                .collect()
        })
        .collect()
}

/// The least element that each element is related to in both directions.
fn least_equivalent(rows: &[Vec<bool>]) -> Vec<usize> {
    (0..rows.len())
        .map(|element| {
            (0..rows.len())
                .find(|&other| rows[element][other] && rows[other][element])
                .unwrap()
        })
        .collect()
}

fn check(system: &System) {
    let expected = system.reference();
    let simulation = system.simulation();
    let blocks = system.block_simulation();
    assert_eq!(rows(&simulation), expected);
    assert_eq!(rows(&blocks), expected);
    assert_eq!(rows(&BinaryRelation::from(&blocks)), expected);

    let projection = least_equivalent(&expected);
    assert_eq!(simulation.symmetric_quotient_projection(), projection);
    assert_eq!(blocks.symmetric_quotient_projection(), projection);
    assert_eq!(rows(&BinaryRelation::from(simulation)), expected);
}

fn nine_states() -> System {
    System::new(
        9,
        &[3],
        &[
            (1, 'a', 2),
            (1, 'a', 3),
            (1, 'b', 4),
            (2, 'a', 2),
            (2, 'b', 2),
            (2, 'a', 3),
            (2, 'b', 4),
            (3, 'b', 4),
            (3, 'c', 7),
            (3, 'b', 2),
            (5, 'c', 3),
            (6, 'c', 3),
            (7, 'a', 8),
        ],
    )
}

#[test]
fn empty_system() {
    let system = System::new(0, &[], &[]);
    assert_eq!(system.simulation().num_elements(), 0);
    assert_eq!(system.simulation().symmetric_quotient_projection(), []);
    assert_eq!(system.block_simulation().num_elements(), 0);
    assert_eq!(system.block_simulation().num_blocks(), 0);
    assert_eq!(
        BinaryRelation::from(&system.block_simulation()),
        BinaryRelation::new(0, false)
    );
}

#[test]
fn no_transitions() {
    let system = System::new(8, &[2, 5], &[]);
    let simulation = system.simulation();
    assert!(simulation.get(1, 3));
    assert!(simulation.get(2, 5));
    assert!(simulation.get(1, 5));
    assert!(!simulation.get(5, 1));
    assert!(!simulation.get(2, 3));
    assert_eq!(system.block_simulation().num_blocks(), 2);
    check(&system);
}

#[test]
fn few_transitions() {
    let system = System::new(
        8,
        &[2],
        &[(1, 'a', 4), (4, 'b', 5), (2, 'b', 5), (1, 'b', 4)],
    );
    assert!(system.simulation().get(4, 1));
    assert!(!system.simulation().get(2, 5));
    check(&system);
}

#[test]
fn nine_state_system() {
    let system = nine_states();
    let simulation = system.simulation();
    for (p, q) in [
        (1, 2),
        (4, 1),
        (4, 2),
        (4, 5),
        (7, 1),
        (7, 2),
        (8, 1),
        (8, 2),
        (8, 5),
    ] {
        assert!(simulation.get(p, q), "{q} simulates {p}");
    }
    for (p, q) in [(2, 1), (3, 1), (3, 2), (5, 2), (5, 1)] {
        assert!(!simulation.get(p, q), "{q} does not simulate {p}");
    }

    check(&system);
}

#[test]
fn projection_to_least_equivalent() {
    let system = nine_states();
    // The states without transitions, 0, 4 and 8, simulate each other, and so do 5 and 6.
    let expected = [0, 1, 2, 3, 0, 5, 5, 7, 0];
    assert_eq!(
        system.simulation().symmetric_quotient_projection(),
        expected
    );
    assert_eq!(
        system.block_simulation().symmetric_quotient_projection(),
        expected
    );
}

#[test]
fn states_and_transitions_of_lts() {
    let transitions = [(1, 7, 4), (1, 7, 0), (1, 7, 4), (0, 9, 0), (1, 7, 0)];
    let lts = Lts::new(
        2,
        transitions.map(|(source, label, target)| {
            (State::from(source), Symbol::new(label), State::from(target))
        }),
    );
    assert_eq!(lts.num_states(), 5);
    assert_eq!(lts.num_labels(), 2);
    assert_eq!(lts.num_transitions(), 3);

    let simulation = lts.simulation(|_| ());
    assert_eq!(simulation.num_elements(), 5);
    assert!(simulation.get(4, 1));
    assert!(!simulation.get(1, 4));
}

#[test]
fn small_random_systems() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..3000 {
        let num_states = rng.random_range(1..=12);
        let num_labels = rng.random_range(1..=4);
        let degree = *[0.5, 1.5, 3.0, 12.0].choose(&mut rng).unwrap();
        check(&System::random(&mut rng, num_states, num_labels, degree));
    }
}

#[test]
fn medium_random_systems() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);

    for _ in 0..200 {
        let num_states = rng.random_range(30..=140);
        let num_labels = *[1, 2, 5, 90].choose(&mut rng).unwrap();
        let degree = *[0.7, 1.5, 6.0].choose(&mut rng).unwrap();
        check(&System::random(&mut rng, num_states, num_labels, degree));
    }
}

/// Two states have incoming transitions under most labels, the others only under a few.
#[test]
fn unevenly_entered_states() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(4);

    for _ in 0..200 {
        let num_states = rng.random_range(10..=40);
        let mut system = System::random(&mut rng, num_states, 30, 6.0);

        for (_, _, target) in &mut system.transitions {
            if rng.random_ratio(3, 4) {
                *target %= 2;
            }
        }

        check(&system);
    }
}

/// Systems with a bit per pair of states in the result, and others with a relation on blocks.
#[test]
fn large_random_systems() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let mut num_in_blocks = 0;

    for (num_states, num_labels, degree) in [
        (256, 3, 5.0),
        (257, 3, 6.0),
        (300, 2, 1.0),
        (300, 300, 1.0),
        (300, 20, 6.0),
        (400, 1, 8.0),
    ] {
        let system = System::random(&mut rng, num_states, num_labels, degree);
        num_in_blocks += usize::from(matches!(system.simulation(), Simulation::Blocks(_)));
        check(&system);
    }

    assert!((1..6).contains(&num_in_blocks));
}

/// Every state has a transition to the next one, so no two of them are equivalent.
#[test]
fn long_chain() {
    let transitions =
        (1..600).map(|state| (State::from(state - 1), Symbol::new(0), State::from(state)));
    let lts = Lts::new(600, transitions);
    let simulation = lts.block_simulation(|_| ());
    assert_eq!(simulation.num_blocks(), 600);
    for (p, q) in [(599, 0), (300, 299), (300, 300), (1, 0), (598, 597)] {
        assert!(simulation.get(p, q));
        assert_eq!(simulation.get(q, p), p == q);
    }
}
