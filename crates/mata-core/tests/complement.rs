//! Complements, and automata with a transition under every symbol.

use std::collections::BTreeSet;

use mata_core::delta::Entry;
use mata_core::nfa::{
    ComplementOptions, Complementation, Determinization, Epsilon, Minimization,
    MinimizationOptions, UnknownSymbol,
};
use mata_core::{Nfa, State, Symbol};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::determinize::{self, transition};
use crate::naive::{self, States};
use crate::{nth_state, random};

/// Both algorithms with `EPSILON` as a symbol.
const OPTIONS: [ComplementOptions; 2] = [
    ComplementOptions {
        algorithm: Complementation::Classical,
        epsilon: Epsilon::Symbol,
    },
    ComplementOptions {
        algorithm: Complementation::Brzozowski,
        epsilon: Epsilon::Symbol,
    },
];

fn assert_correct(nfa: &Nfa, symbols: &[Symbol]) {
    for options in OPTIONS {
        let complement = nfa.complement_with(symbols, options);
        assert_eq!(complement.initial.len(), 1);
        assert!(complement.delta.has_unique_targets());

        for state in complement.states() {
            let used = complement.delta[state].iter().map(Entry::key);
            assert!(used.eq(symbols.iter().copied()));
        }

        // With the final states exchanged once more, it accepts what `nfa` does.
        let mut same = complement.clone();
        same.finals = same
            .states()
            .filter(|&state| !complement.finals.contains(state))
            .collect();

        let pair = [naive::initial(nfa), naive::initial(&same)];
        assert!(naive::is_equivalent([nfa, &same], [pair], symbols));

        assert!(
            nfa.clone()
                .into_complement(symbols, options)
                .is_identical(&complement)
        );
    }
}

#[test]
fn random_states() {
    let mut num_large = 0;

    for seed in 0..80 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut nfa = random::grouped_nfa(&mut rng);
        let symbols = determinize::some_symbols(&nfa, &mut rng);
        let used = nfa.delta.used_keys().to_vec();

        let num_states = nfa.determinize().num_states();

        if num_states > 200 {
            continue;
        }

        num_large += usize::from(num_states >= 10);

        assert_correct(&nfa, &symbols);
        assert_correct(&nfa, &used);

        nfa = nfa.determinize_with(Determinization {
            epsilon: Epsilon::Symbol,
            ..Determinization::default()
        });

        assert_correct(&nfa, &symbols);
        assert_correct(&nfa, &used);
    }

    assert!(num_large > 5, "{num_large}");
}

#[test]
fn empty_language() {
    assert_correct(&Nfa::new(), &[0, 1].map(Symbol::new));
}

/// The states that lie on no accepting run get no state in the complement.
#[test]
fn useless_states() {
    let symbols = [0, 1].map(Symbol::new);
    let mut nfa = Nfa::new();
    nfa.initial.insert(0);
    nfa.finals.insert(1);

    // States 2 and 3 reach no final state, and no run reaches state 4.
    for (source, symbol, target) in [(0, 0, 1), (0, 1, 2), (2, 0, 3), (4, 0, 1)] {
        transition(&mut nfa, source, symbol, target);
    }

    assert!(nfa.is_deterministic());
    let mut nondeterministic = nfa.clone();
    transition(&mut nondeterministic, 0, 0, 2);

    for nfa in [nfa, nondeterministic] {
        for options in OPTIONS {
            assert_eq!(nfa.complement_with(symbols, options).num_states(), 3);
        }

        assert_correct(&nfa, &symbols);
    }
}

#[test]
fn no_symbols() {
    let mut nfa = Nfa::new();
    transition(&mut nfa, 0, 0, 0);
    nfa.initial.insert(0);
    assert_correct(&nfa, &[]);
    nfa.finals.insert(0);
    assert_correct(&nfa, &[]);
}

#[test]
fn minimal_dfa() {
    for seed in 0..100 {
        let nfa = random::grouped_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let used = nfa.delta.used_keys();

        if nfa.determinize().num_states() > 30 {
            continue;
        }

        let dfa = nfa.minimize_with(MinimizationOptions {
            algorithm: Minimization::Brzozowski,
            epsilon: Epsilon::Symbol,
        });
        assert!(naive::is_equivalent(
            [&nfa, &dfa],
            [[naive::initial(&nfa), naive::initial(&dfa)]],
            used
        ));
        assert!(dfa.initial.len() == 1 && dfa.delta.has_unique_targets());

        // No two states accept the same words, and only the initial one may accept none.
        let single = |state: State| States::from([state]);
        let states = dfa.states().collect::<Vec<_>>();

        for (index, &p) in states.iter().enumerate() {
            for &q in &states[..index] {
                assert!(!naive::is_equivalent(
                    [&dfa, &dfa],
                    [[single(p), single(q)]],
                    used
                ));
            }

            if !dfa.initial.contains(p) {
                assert!(!naive::is_equivalent(
                    [&dfa, &dfa],
                    [[single(p), States::new()]],
                    used
                ));
            }
        }
    }
}

const SEEDS: u64 = 300;

#[test]
fn deterministic() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let transitions = nfa.delta.transitions();
        let sources = transitions
            .clone()
            .map(|t| (t.source, t.symbol))
            .collect::<BTreeSet<_>>();

        let has_unique_targets = sources.len() == transitions.count();
        let expected = nfa.initial.len() == 1 && has_unique_targets;
        assert_eq!(nfa.is_deterministic(), expected);
    }
}

#[test]
fn missing_transitions() {
    let symbols = [0, 1, 5].map(Symbol::new);

    for nfa in random::nfas_with_epsilon(SEEDS) {
        let num_states = nfa.num_states();
        let last = nth_state(num_states - 1);
        let new = nth_state(num_states);
        let far = nth_state(num_states + 2);

        for sink in [None, Some(last), Some(far)] {
            let mut completed = nfa.clone();
            let used = completed.make_complete(symbols, sink);
            let target = sink.unwrap_or(new);
            assert_eq!(used, Some(target));

            let sink_is_new = target.index() >= num_states;
            let expected_states = num_states.max(target.index() + 1);
            assert_eq!(completed.num_states(), expected_states);

            for state in completed.states() {
                let is_completed = state.index() < num_states || state == target;

                for symbol in [0, 1, 2, 5]
                    .map(Symbol::new)
                    .into_iter()
                    .chain([Symbol::EPSILON])
                {
                    let old = nfa.delta[state].targets(symbol);
                    let targets = completed.delta[state].targets(symbol);

                    if old.is_empty() && is_completed && symbols.contains(&symbol) {
                        assert_eq!(targets, [target]);
                    } else {
                        assert_eq!(targets, old);
                    }
                }
            }

            for symbols in [&symbols[..], &symbols[1..]] {
                let again = completed.clone().make_complete(symbols, Some(target));
                assert_eq!(again.is_some(), sink_is_new && target != new);
            }
        }

        assert_eq!(nfa.clone().make_complete(b"", None), None);
    }
}

#[test]
fn complete() {
    let symbols = [Symbol::new(0), Symbol::new(1), Symbol::EPSILON];

    for mut nfa in random::nfas_with_epsilon(SEEDS) {
        let is_total = |nfa: &Nfa| {
            nfa.reachable_states()
                .iter()
                .all(|state| nfa.delta[state].len() == symbols.len())
        };

        assert_eq!(nfa.is_complete(symbols), Ok(is_total(&nfa)));
        nfa.make_complete(symbols, None);
        assert!(is_total(&nfa));
        assert_eq!(nfa.is_complete(symbols), Ok(true));
    }
}

#[test]
fn used_symbols() {
    for mut nfa in random::nfas_with_epsilon(SEEDS) {
        let mut expected = nfa
            .delta
            .transitions()
            .map(|transition| transition.symbol)
            .collect::<BTreeSet<_>>();

        assert!(nfa.used_symbols().iter().eq(&expected));

        let (state, new) = (State::from(0), Symbol::new(7));
        nfa.delta.insert(state, new, state);
        expected.insert(new);
        assert!(nfa.used_symbols().iter().eq(&expected));
    }
}

#[test]
fn unknown_symbols() {
    let mut nfa = Nfa::new();
    let [first, second, third] = [0, 1, 2].map(State::from);
    let [a, b, c] = [0, 1, 2].map(Symbol::new);
    nfa.delta.insert(first, a, second);
    nfa.delta.insert(first, c, first);
    nfa.delta.insert(third, c, third);
    assert_eq!(nfa.is_complete([a, b]), Ok(true));

    // The state misses b too, but the symbol that is not expected comes first.
    nfa.initial.insert(first);
    let error = UnknownSymbol { symbol: c };
    assert_eq!(nfa.is_complete([a, b]), Err(error));
    assert_eq!(nfa.is_complete([a]), Err(error));
    assert_eq!(nfa.is_complete([b, c]), Err(UnknownSymbol { symbol: a }));
    assert_eq!(nfa.is_complete(b""), Err(UnknownSymbol { symbol: a }));
    assert_eq!(
        error.to_string(),
        "is_complete: encountered a symbol that is not in the provided alphabet"
    );

    // A state without transitions ends the search.
    assert_eq!(nfa.is_complete([a, c]), Ok(false));
}

#[test]
fn complement() {
    let symbols = [0, 1].map(Symbol::new);
    let words = naive::all_words(&symbols, 5);

    for mut nfa in random::nfas_with_epsilon(SEEDS) {
        // Only the first of several transitions stays, and at most one initial state.
        let transitions = nfa.delta.transitions().collect::<Vec<_>>();
        nfa.initial = nfa.initial.first().copied().into_iter().collect();

        for [last, next] in transitions.array_windows() {
            if (last.source, last.symbol) == (next.source, next.symbol) {
                nfa.delta.remove(next.source, next.symbol, next.target);
            }
        }

        for sink in [None, Some(nth_state(nfa.num_states() + 1))] {
            let mut complement = nfa.clone();
            complement.complement_deterministic(&symbols, sink);

            for word in &words {
                let is_accepted = naive::accepts(&nfa, word, Epsilon::Symbol);
                assert_eq!(complement.accepts_with(word, Epsilon::Symbol), !is_accepted);
            }
        }
    }
}
