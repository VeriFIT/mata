//! Slow and simple versions of what automata do with words, by the sets of states that they are in, and comparisons of
//! languages by them.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use mata_core::delta::Entry;
use mata_core::nfa::{Epsilon, InclusionAlgorithm, InclusionOptions};
use mata_core::{Level, Nfa, Nft, Renaming, Run, State, Symbol, Transition, Word};

use crate::nth_state;

pub(crate) type States = BTreeSet<State>;

/// A copy of `nfa` with `EPSILON` in place of the symbol 2.
pub(crate) fn with_epsilon(nfa: &Nfa) -> Nfa {
    let symbol = |symbol: Symbol| {
        if symbol.value() == 2 {
            Symbol::EPSILON
        } else {
            symbol
        }
    };

    let mut copy = Nfa::with_states(nfa.num_states());

    for t in nfa.delta.transitions() {
        copy.delta.insert(t.source, symbol(t.symbol), t.target);
    }

    copy.initial.clone_from(&nfa.initial);
    copy.finals.clone_from(&nfa.finals);

    copy
}

/// Each of the words with each of `symbols` after it.
pub(crate) fn longer_words(words: &[Word], symbols: &[Symbol]) -> Vec<Word> {
    words
        .iter()
        .flat_map(|word| {
            symbols
                .iter()
                .map(move |&symbol| [word.as_slice(), &[symbol]].concat())
        })
        .collect()
}

/// All words of at most `max_len` symbols, the shorter ones first and those of one length in the order of `symbols`.
pub(crate) fn all_words(symbols: &[Symbol], max_len: usize) -> Vec<Word> {
    iter::successors(Some(vec![Word::new()]), |words| {
        Some(longer_words(words, symbols))
    })
    .take(max_len + 1)
    .flatten()
    .collect()
}

pub(crate) fn initial(nfa: &Nfa) -> States {
    nfa.initial.iter().copied().collect()
}

/// The states after `symbol` from `states`.
pub(crate) fn step(nfa: &Nfa, states: &States, symbol: Symbol) -> States {
    let entry = |state| nfa.delta[state].iter().find(|entry| entry.key() == symbol);

    states
        .iter()
        .copied()
        .filter_map(entry)
        .flat_map(Entry::targets)
        .copied()
        .collect()
}

pub(crate) fn closure(nfa: &Nfa, mut states: States, epsilons: &[Symbol]) -> States {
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
pub(crate) fn is_nothing(symbol: Symbol, epsilon: Epsilon) -> bool {
    match epsilon {
        Epsilon::Symbol => false,
        Epsilon::Nothing => symbol.is_epsilon(),
        Epsilon::NothingFrom(first) => symbol >= first,
    }
}

/// The states after every prefix of `word`, from the empty one on.
pub(crate) fn run(nfa: &Nfa, word: &[Symbol], epsilon: Epsilon) -> Vec<States> {
    let mut epsilons = nfa.used_symbols().to_vec();
    epsilons.retain(|&symbol| is_nothing(symbol, epsilon));

    let mut run = vec![closure(nfa, initial(nfa), &epsilons)];

    for &symbol in word {
        let states = &run[run.len() - 1];

        run.push(if is_nothing(symbol, epsilon) {
            states.clone()
        } else {
            closure(nfa, step(nfa, states, symbol), &epsilons)
        });
    }

    run
}

/// Whether one of the states is final.
pub(crate) fn is_accepting(nfa: &Nfa, states: &States) -> bool {
    states.iter().any(|&state| nfa.finals.contains(state))
}

pub(crate) fn accepts(nfa: &Nfa, word: &[Symbol], epsilon: Epsilon) -> bool {
    run(nfa, word, epsilon)
        .last()
        .is_some_and(|states| is_accepting(nfa, states))
}

/// Whether `nfa` accepts all words over `symbols`.
fn is_universal(nfa: &Nfa, symbols: &[Symbol], epsilon: Epsilon) -> bool {
    let is_silent = |symbol: &Symbol| is_nothing(*symbol, epsilon);
    let epsilons = nfa
        .used_symbols()
        .iter()
        .copied()
        .filter(is_silent)
        .collect::<Vec<_>>();

    let letters = symbols
        .iter()
        .filter(|symbol| !is_silent(symbol))
        .collect::<Vec<_>>();

    let mut stack = vec![closure(nfa, initial(nfa), &epsilons)];
    let mut visited = BTreeSet::from_iter(stack.clone());

    while let Some(states) = stack.pop() {
        if !is_accepting(nfa, &states) {
            return false;
        }

        for &&letter in &letters {
            let next = closure(nfa, step(nfa, &states, letter), &epsilons);

            if visited.insert(next.clone()) {
                stack.push(next);
            }
        }
    }

    true
}

/// Checks a word over `symbols` that `nfa` should reject, or that there is no such word.
#[track_caller]
pub(crate) fn check_rejected_word(
    nfa: &Nfa,
    symbols: &[Symbol],
    epsilon: Epsilon,
    word: Option<Word>,
) {
    if let Some(word) = word {
        assert!(word.iter().all(|symbol| symbols.contains(symbol)));
        assert!(!accepts(nfa, &word, epsilon), "{nfa:?} accepts {word:?}");
    } else {
        assert!(
            is_universal(nfa, symbols, epsilon),
            "{nfa:?} rejects a word"
        );
    }
}

/// The states that each new state stands for.
pub(crate) fn merged_states(renaming: &Renaming) -> Vec<Vec<State>> {
    let mut states = vec![Vec::new(); renaming.num_new_states()];

    for (old, new) in renaming {
        states[new.index()].push(old);
    }

    states
}

/// `nfa` with the numbers of the states in another automaton that stand for the same. The names say what the states of
/// the two automata stand for.
pub(crate) fn renumbered<T: Ord>(nfa: &Nfa, names: &[T], other_names: &[T]) -> Nfa {
    assert_eq!(names.len(), nfa.num_states());
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());

    let numbers = (0..).map(nth_state);
    let numbers = other_names.iter().zip(numbers).collect::<BTreeMap<_, _>>();
    let number = |state: State| numbers[&names[state.index()]];

    let mut renumbered = Nfa::with_states(other_names.len());
    let transitions = nfa.delta.transitions();
    renumbered
        .delta
        .extend(transitions.map(|t| Transition::new(number(t.source), t.symbol, number(t.target))));

    renumbered
        .initial
        .extend(nfa.initial.iter().copied().map(number));

    renumbered
        .finals
        .extend(nfa.finals.iter().copied().map(number));

    renumbered
}

/// The comparison of automata in which `EPSILON` is a symbol like the others.
pub(crate) const OVER_SYMBOLS: InclusionOptions = InclusionOptions {
    algorithm: InclusionAlgorithm::Antichains,
    epsilon: Epsilon::Symbol,
};

/// The pairs of sets of states that the two automata are in after the same word over `symbols`, from the pairs `starts`
/// on.
pub(crate) fn common_sets(
    [left, right]: [&Nfa; 2],
    starts: impl IntoIterator<Item = [States; 2]>,
    symbols: &[Symbol],
) -> BTreeSet<[States; 2]> {
    let mut stack = starts.into_iter().collect::<Vec<_>>();
    let mut visited = stack.iter().cloned().collect::<BTreeSet<_>>();

    while let Some([left_states, right_states]) = stack.pop() {
        for &symbol in symbols {
            let next = [
                step(left, &left_states, symbol),
                step(right, &right_states, symbol),
            ];

            if visited.insert(next.clone()) {
                stack.push(next);
            }
        }
    }

    visited
}

/// Whether the same words over `symbols` lead from both sets of each pair to final states.
pub(crate) fn is_equivalent(
    nfas: [&Nfa; 2],
    pairs: impl IntoIterator<Item = [States; 2]>,
    symbols: &[Symbol],
) -> bool {
    let [left, right] = nfas;

    common_sets(nfas, pairs, symbols)
        .iter()
        .all(|[a, b]| is_accepting(left, a) == is_accepting(right, b))
}

pub(crate) fn is_same(left: &Nfa, right: &Nfa) -> bool {
    let nfas = [left, right];
    is_equivalent(nfas, [nfas.map(initial)], &used_symbols(nfas))
}

pub(crate) fn is_included(smaller: &Nfa, bigger: &Nfa) -> bool {
    let nfas = [smaller, bigger];

    common_sets(nfas, [nfas.map(initial)], &used_symbols(nfas))
        .iter()
        .all(|[a, b]| !is_accepting(smaller, a) || is_accepting(bigger, b))
}

/// The symbols of both automata, of which some may come twice.
fn used_symbols(nfas: [&Nfa; 2]) -> Vec<Symbol> {
    nfas.map(|nfa| nfa.delta.used_keys().to_vec()).concat()
}

/// Whether `run` is a run of `nfa` from an initial to a final state.
pub(crate) fn is_accepting_run(nfa: &Nfa, run: &Run) -> bool {
    run.path.len() == run.word.len() + 1
        && nfa.initial.contains(run.path[0])
        && nfa.finals.contains(run.path[run.word.len()])
        && run
            .path
            .array_windows()
            .zip(&run.word)
            .all(|(&[source, target], &symbol)| nfa.delta.contains(source, symbol, target))
}

/// What a product does from a pair of states, by its definition.
pub(crate) fn product_moves(
    [left, right]: [&Nfa; 2],
    (left_state, right_state): (State, State),
    epsilon: Epsilon,
) -> BTreeSet<(Symbol, (State, State))> {
    let mut moves = BTreeSet::new();

    for (symbol, left_target) in left.delta[left_state].moves() {
        if is_nothing(symbol, epsilon) {
            moves.insert((symbol, (left_target, right_state)));
            continue;
        }

        for (other, right_target) in right.delta[right_state].moves() {
            if symbol == other {
                moves.insert((symbol, (left_target, right_target)));
            }
        }
    }

    for (symbol, right_target) in right.delta[right_state].moves() {
        if is_nothing(symbol, epsilon) {
            moves.insert((symbol, (left_state, right_target)));
        }
    }

    moves
}

/// The greatest relation within `is_allowed` in which every transition of a state has an answer from each related
/// state. With `both_ways`, the states also have to answer the transitions of the related ones.
pub(crate) fn greatest_relation(
    nfa: &Nfa,
    both_ways: bool,
    is_allowed: impl Fn(State, State) -> bool,
) -> Vec<Vec<bool>> {
    let mut related: Vec<Vec<bool>> = nfa
        .states()
        .map(|p| nfa.states().map(|q| is_allowed(p, q)).collect())
        .collect();

    loop {
        let is_answered = |p: State, q: State| {
            nfa.delta[p].moves().all(|(symbol, target)| {
                nfa.delta[q]
                    .targets(symbol)
                    .iter()
                    .any(|answer| related[target][*answer])
            })
        };

        let next: Vec<Vec<bool>> = nfa
            .states()
            .map(|p| {
                nfa.states()
                    .map(|q| {
                        related[p][q] && is_answered(p, q) && (!both_ways || is_answered(q, p))
                    })
                    .collect()
            })
            .collect();

        if next == related {
            return related;
        }

        related = next;
    }
}

/// The indices of `states`.
pub(crate) fn indices(states: &[State]) -> Vec<usize> {
    states.iter().map(|state| state.index()).collect()
}

/// What the accepting runs of at most `max_rows` returns to level 0 read, level by level.
///
/// `EPSILON` stands for a level from which a run reads nothing, and `DONT_CARE` reads any of `letters`.
pub(crate) fn level_words(nft: &Nft, letters: &[Symbol], max_rows: usize) -> BTreeSet<Word> {
    let num_levels = nft.levels().num_levels();
    let transitions = nft.automaton().delta.transitions().collect::<Vec<_>>();

    let mut runs = nft
        .automaton()
        .initial
        .iter()
        .map(|&state| (state, Word::new()))
        .collect::<BTreeSet<_>>();

    let mut accepted = BTreeSet::new();

    // Every transition reads from a level at least.
    for _ in 0..=max_rows * num_levels {
        let mut longer = BTreeSet::new();

        for (state, word) in &runs {
            if nft.automaton().finals.contains(*state) {
                accepted.insert(word.clone());
            }

            for t in transitions.iter().filter(|t| t.source == *state) {
                let source = nft.levels().level(t.source).index();

                let end = match nft.levels().level(t.target) {
                    Level::ZERO => num_levels,
                    level => level.index(),
                };

                let read = if t.symbol == Symbol::DONT_CARE {
                    letters
                } else {
                    &[t.symbol]
                };

                let words =
                    (source..end).fold(vec![word.clone()], |words, _| longer_words(&words, read));

                for word in words {
                    if word.len() <= max_rows * num_levels {
                        longer.insert((t.target, word));
                    }
                }
            }
        }

        runs = longer;
    }

    accepted
}
