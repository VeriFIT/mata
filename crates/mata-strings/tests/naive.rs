//! Slow and simple versions of what automata do with words, by the sets of states that they are in.

use std::collections::BTreeSet;
use std::iter;

use mata_core::delta::Entry;
use mata_core::nfa::Epsilon;
use mata_core::{Nfa, State, Symbol, Word};

type States = BTreeSet<State>;

/// All words of at most `max_len` symbols, the shorter ones first and those of one length in the order of `symbols`.
pub(crate) fn all_words(symbols: &[Symbol], max_len: usize) -> Vec<Word> {
    let longer = |words: &Vec<Word>| {
        let next = words.iter().flat_map(|word| {
            symbols
                .iter()
                .map(move |&symbol| [word.as_slice(), &[symbol]].concat())
        });

        Some(next.collect::<Vec<_>>())
    };

    iter::successors(Some(vec![Word::new()]), longer)
        .take(max_len + 1)
        .flatten()
        .collect()
}

/// The states after `symbol` from `states`.
fn step(nfa: &Nfa, states: &States, symbol: Symbol) -> States {
    let entry = |state| nfa.delta[state].iter().find(|entry| entry.key() == symbol);

    states
        .iter()
        .copied()
        .filter_map(entry)
        .flat_map(Entry::targets)
        .copied()
        .collect()
}

fn closure(nfa: &Nfa, mut states: States, epsilons: &[Symbol]) -> States {
    loop {
        let num_states = states.len();

        for &epsilon in epsilons {
            states.append(&mut step(nfa, &states, epsilon));
        }

        if states.len() == num_states {
            return states;
        }
    }
}

/// Whether `symbol` stands for nothing.
fn is_nothing(symbol: Symbol, epsilon: Epsilon) -> bool {
    match epsilon {
        Epsilon::Symbol => false,
        Epsilon::Nothing => symbol.is_epsilon(),
        Epsilon::NothingFrom(first) => symbol >= first,
    }
}

/// Whether a run reads `word` from an initial to a final state.
pub(crate) fn accepts(nfa: &Nfa, word: &[Symbol], epsilon: Epsilon) -> bool {
    let mut epsilons = nfa.used_symbols().to_vec();
    epsilons.retain(|&symbol| is_nothing(symbol, epsilon));

    let initial = nfa.initial.iter().copied().collect();
    let letters = word.iter().filter(|&&symbol| !is_nothing(symbol, epsilon));

    let last = letters.fold(closure(nfa, initial, &epsilons), |states, &symbol| {
        closure(nfa, step(nfa, &states, symbol), &epsilons)
    });

    last.iter().any(|&state| nfa.finals.contains(state))
}
