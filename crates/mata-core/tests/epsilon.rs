//! Operations on automata in which `EPSILON` stands for nothing.

use mata_core::nfa::{
    BlockSize, BoundedWords, ComplementOptions, Complementation, Determinization, Direction,
    Epsilon, Granularity, LengthCollapse, Minimization, MinimizationOptions, PredicateCollapse,
    ResidualConstruction, ResidualOptions, SubsetConstruction, SubsetReduction,
};
use mata_core::{Nfa, Symbol};

use crate::naive::{self, is_included, is_same};
use crate::random;

const SEEDS: u64 = 300;
const LETTERS: [Symbol; 2] = [Symbol::new(0), Symbol::new(1)];
const SYMBOLS: [Symbol; 3] = [LETTERS[0], LETTERS[1], Symbol::EPSILON];

/// An automaton for the same words that has no transitions under `EPSILON`.
pub(crate) fn without_epsilon(nfa: &Nfa) -> Nfa {
    let mut copy = nfa.clone();
    copy.remove_epsilon(Symbol::EPSILON);

    copy
}

/// Random automata, and automata for the same words without `EPSILON`.
fn automata() -> impl Iterator<Item = (Nfa, Nfa)> {
    random::nfas_with_epsilon(SEEDS).map(|nfa| {
        let copy = without_epsilon(&nfa);
        (nfa, copy)
    })
}

#[track_caller]
fn check(result: &Nfa, expected: &Nfa) {
    assert!(!result.used_symbols().contains(&Symbol::EPSILON));
    assert!(is_same(result, expected));
}

#[test]
fn determinization() {
    for (nfa, expected) in automata() {
        check(&nfa.determinize(), &expected);
        check(&nfa.clone().into_dfa(Epsilon::Nothing), &expected);

        for construction in [
            SubsetConstruction::Classical,
            SubsetConstruction::FourRussians(BlockSize::default()),
        ] {
            for reduction in [
                None,
                Some(SubsetReduction::Bisimulation),
                Some(SubsetReduction::Simulation),
                Some(SubsetReduction::Adaptive),
            ] {
                let dfa = nfa.determinize_with(Determinization {
                    construction,
                    reduction,
                    symbols: Some(&SYMBOLS),
                    ..Determinization::default()
                });

                assert!(dfa.is_deterministic());
                check(&dfa, &expected);
            }
        }
    }
}

/// Every macrostate has the states after some word without those that only `EPSILON` leads to.
#[test]
fn macrostates() {
    for (nfa, _) in automata() {
        let (dfa, subsets) = nfa.determinize_with_subsets(Determinization::default());

        for transition in dfa.delta.transitions() {
            let [source, target] =
                [transition.source, transition.target].map(|state| subsets[state].iter().copied());
            let closed = naive::closure(&nfa, source.collect(), &[Symbol::EPSILON]);
            assert!(target.eq(naive::step(&nfa, &closed, transition.symbol)));
        }
    }
}

#[test]
fn minimization() {
    for (nfa, expected) in automata() {
        let minimal = nfa.minimize();
        check(&minimal, &expected);
        assert!(minimal.is_minimal());

        let by_brzozowski = nfa.minimize_with(MinimizationOptions {
            algorithm: Minimization::Brzozowski,
            ..MinimizationOptions::default()
        });

        check(&by_brzozowski, &expected);
        assert_eq!(by_brzozowski.num_states(), minimal.num_states());
    }
}

#[test]
fn complements() {
    let words = naive::all_words(&LETTERS, 4);

    for (nfa, _) in automata() {
        for algorithm in [Complementation::Classical, Complementation::Brzozowski] {
            let options = ComplementOptions {
                algorithm,
                ..ComplementOptions::default()
            };

            // `EPSILON` is no symbol that a word could have.
            for complement in [
                nfa.complement(SYMBOLS),
                nfa.complement_with(SYMBOLS, options),
                nfa.clone().into_complement(SYMBOLS, options),
            ] {
                assert_eq!(complement.is_complete(LETTERS), Ok(true));

                for word in &words {
                    assert_ne!(
                        complement.accepts(word),
                        naive::accepts(&nfa, word, Epsilon::Nothing)
                    );
                }
            }
        }
    }
}

#[test]
fn differences() {
    let automata = automata().collect::<Vec<_>>();
    let words = naive::all_words(&LETTERS, 4);

    for [(left, left_copy), (right, _)] in automata.as_chunks().0 {
        let difference = left.difference(right);
        assert!(!difference.used_symbols().contains(&Symbol::EPSILON));
        assert!(is_included(&difference, left_copy));

        for word in &words {
            let [in_left, in_right] =
                [left, right].map(|nfa| naive::accepts(nfa, word, Epsilon::Nothing));
            assert_eq!(difference.accepts(word), in_left && !in_right);
        }
    }
}

#[test]
fn residual_automata() {
    for (nfa, expected) in automata() {
        check(&nfa.residual_automaton(), &expected);

        for direction in [Direction::Forward, Direction::Backward] {
            for construction in [ResidualConstruction::After, ResidualConstruction::During] {
                let residual = nfa.residual_automaton_with(ResidualOptions {
                    direction,
                    construction,
                    ..ResidualOptions::default()
                });

                check(&residual, &expected);
            }
        }
    }
}

#[test]
fn collapses() {
    let automata = automata().collect::<Vec<_>>();

    for [(nfa, nfa_copy), (predicate, predicate_copy)] in automata.as_chunks().0 {
        assert!(
            nfa.collapse_by_length(2)
                .is_identical(&nfa_copy.collapse_by_length(2))
        );
        assert!(
            nfa.collapse_by_predicates([predicate])
                .is_identical(&nfa_copy.collapse_by_predicates([predicate_copy]))
        );

        let options = LengthCollapse {
            words: BoundedWords::Readable,
            direction: Direction::Backward,
            ..LengthCollapse::default()
        };

        let collapsed = nfa.collapse_by_length_with(1, options);
        check_larger(&collapsed, nfa_copy);

        let options = PredicateCollapse {
            granularity: Granularity::Languages,
            direction: Direction::Backward,
            ..PredicateCollapse::default()
        };

        let collapsed = nfa.collapse_by_predicates_with([predicate], options);
        check_larger(&collapsed, nfa_copy);
    }
}

#[track_caller]
fn check_larger(collapsed: &Nfa, nfa: &Nfa) {
    assert!(!collapsed.used_symbols().contains(&Symbol::EPSILON));
    assert!(is_included(nfa, collapsed));
}

#[test]
fn universality() {
    let words = naive::all_words(&LETTERS, 5);
    let mut num_universal = 0;

    for (nfa, _) in automata() {
        // Most automata do not accept everything otherwise.
        let mut nfa = nfa;
        nfa.finals.extend(nfa.states());

        let is_rejected = |word: &[Symbol]| !naive::accepts(&nfa, word, Epsilon::Nothing);
        let word = nfa.find_rejected_word(SYMBOLS);
        assert_eq!(nfa.is_universal(SYMBOLS), word.is_none());

        if let Some(word) = word {
            assert!(word.iter().all(|symbol| LETTERS.contains(symbol)));
            assert!(is_rejected(&word));
        } else {
            assert!(!words.iter().any(|word| is_rejected(word)));
            num_universal += 1;
        }
    }

    assert!(num_universal > 10, "{num_universal}");
}
