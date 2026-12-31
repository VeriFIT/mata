//! Random automata.

use mata_core::delta::Entry;
use mata_core::{
    Automaton, Delta, Interval, Key, Level, Levels, Nfa, Nft, State, Symbol, Transducer,
    Transition, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};

use crate::{naive, nth_state};

/// The symbols of the random automata.
pub(crate) const SYMBOLS: [Symbol; 3] = [Symbol::new(0), Symbol::new(1), Symbol::new(2)];

pub(crate) fn state(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> State {
    nth_state(rng.random_range(0..num_states))
}

/// Fewer than `max_count` states, some of which can be the same.
fn some_states(rng: &mut Xoshiro256PlusPlus, num_states: usize, max_count: usize) -> Vec<State> {
    let count = rng.random_range(0..max_count);
    (0..count).map(|_| state(rng, num_states)).collect()
}

pub(crate) fn transitions(
    rng: &mut Xoshiro256PlusPlus,
    num_states: usize,
    num_symbols: u32,
    count: usize,
) -> Vec<Transition> {
    (0..count)
        .map(|_| {
            let source = state(rng, num_states);
            let symbol = Symbol::new(rng.random_range(0..num_symbols));

            Transition::new(source, symbol, state(rng, num_states))
        })
        .collect()
}

pub(crate) fn nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let num_states = rng.random_range(1..12);
    let count = rng.random_range(0..3 * num_states);
    let mut nfa = Nfa::with_states(num_states);
    nfa.delta.extend(transitions(rng, num_states, 3, count));

    nfa.initial.extend(some_states(rng, num_states, 3));
    nfa.finals.extend(some_states(rng, num_states, 3));

    nfa
}

/// Pairs of automata.
pub(crate) fn pairs(count: u64) -> impl Iterator<Item = [Nfa; 2]> {
    (0..count).map(|seed| {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        [nfa(&mut rng), nfa(&mut rng)]
    })
}

/// Automata over the symbols 0, 1 and `EPSILON`.
pub(crate) fn nfas_with_epsilon(count: u64) -> impl Iterator<Item = Nfa> {
    (0..count).map(|seed| naive::with_epsilon(&nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed))))
}

/// An automaton over the symbols below `num_symbols`. It has only the states that its parts mention.
pub(crate) fn small_nfa(rng: &mut Xoshiro256PlusPlus, max_states: usize, num_symbols: u32) -> Nfa {
    let num_states = rng.random_range(1..=max_states);
    let mut nfa = Nfa::new();

    for _ in 0..rng.random_range(0..3 * num_states) {
        let symbol = Symbol::new(rng.random_range(0..num_symbols));
        nfa.delta
            .insert(state(rng, num_states), symbol, state(rng, num_states));
    }

    nfa.initial.extend(some_states(rng, num_states, 3));
    nfa.finals.extend(some_states(rng, num_states, 3));

    nfa
}

/// An automaton with transitions under a few groups of symbols, where most symbols of a group have the same ones.
pub(crate) fn grouped_nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let max_states = [10, 10, 10, 150][rng.random_range(0..4)];
    let num_states = rng.random_range(1..max_states);
    let largest_symbol = [3, 40, 5_000, u32::MAX][rng.random_range(0..4)];
    let mut nfa = Nfa::with_states(num_states);

    for _ in 0..rng.random_range(1..4) {
        let symbols = (0..rng.random_range(1..4))
            .map(|_| rng.random_range(0..=largest_symbol))
            .collect::<Vec<_>>();

        for _ in 0..rng.random_range(0..num_states + 3) {
            let [source, target] = [0; 2].map(|_| rng.random_range(0..num_states));

            for &symbol in &symbols {
                if rng.random_ratio(29, 30) {
                    let [source, target] = [source, target].map(nth_state);
                    nfa.delta.insert(source, symbol, target);
                }
            }
        }
    }

    for _ in 0..rng.random_range(0..4) {
        nfa.initial.insert(state(rng, num_states));
        nfa.finals.insert(state(rng, num_states));
    }

    nfa
}

/// Automata with many similar states, which have up to `max_degree` transitions of their own.
pub(crate) fn nfas_with_copies(
    count: u64,
    max_states: usize,
    max_degree: usize,
) -> impl Iterator<Item = Nfa> {
    (0..count).map(move |seed| {
        nfa_with_copies(
            &mut Xoshiro256PlusPlus::seed_from_u64(seed),
            max_states,
            max_degree,
        )
    })
}

fn nfa_with_copies(rng: &mut Xoshiro256PlusPlus, max_states: usize, max_degree: usize) -> Nfa {
    let num_states = rng.random_range(1..=max_states);
    let max_degree = rng.random_range(1..=max_degree);
    let mut nfa = Nfa::with_states(num_states);
    let states: Vec<State> = nfa.states().collect();

    for (index, &source) in states.iter().enumerate() {
        // Every other state has the transitions of a state before it, and maybe one more.
        if index > 0 && rng.random_bool(0.5) {
            let copied = states[rng.random_range(0..index)];
            for entry in &nfa.delta[copied].clone() {
                nfa.delta.insert_entry(source, entry.clone());
            }

            if nfa.finals.contains(copied) {
                nfa.finals.insert(source);
            }

            if rng.random_bool(0.7) {
                continue;
            }
        } else if rng.random_bool(0.3) {
            nfa.finals.insert(source);
        }

        for _ in 0..rng.random_range(0..max_degree) {
            let symbol = Symbol::new(rng.random_range(0..3));
            nfa.delta.insert(source, symbol, state(rng, num_states));
        }
    }

    nfa.initial.extend(some_states(rng, num_states, 4));

    nfa
}

/// Automata of layers, where every third state of a layer has transitions to every third state of the next one, but not
/// to the same ones. Whether two states accept the same words depends on all layers after them.
pub(crate) fn layered_nfas(count: u64) -> impl Iterator<Item = Nfa> {
    (0..count).map(|seed| layered_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed)))
}

fn layered_nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    const NUM_KINDS: usize = 3;
    const STATES_PER_KIND: usize = 4;
    const WIDTH: usize = NUM_KINDS * STATES_PER_KIND;

    let num_layers = rng.random_range(2..7);
    let mut nfa = Nfa::with_states(num_layers * WIDTH);
    let mut states: Vec<State> = nfa.states().collect();
    states.shuffle(rng);

    for state in states[..WIDTH].iter().step_by(NUM_KINDS) {
        nfa.finals.insert(*state);
    }

    for layers in states.chunks(WIDTH).collect::<Vec<_>>().windows(2) {
        for kind in 0..NUM_KINDS {
            for symbol in SYMBOLS {
                let target_kind = rng.random_range(0..NUM_KINDS);

                for source in layers[1].iter().skip(kind).step_by(NUM_KINDS) {
                    for _ in 0..rng.random_range(1..3) {
                        let position = rng.random_range(0..STATES_PER_KIND) * NUM_KINDS;
                        nfa.delta
                            .insert(*source, symbol, layers[0][position + target_kind]);
                    }
                }
            }
        }
    }

    nfa.initial.insert(states[states.len() - 1]);

    nfa
}

/// A deterministic automaton, complete over the three symbols if `is_complete`.
pub(crate) fn dfa(rng: &mut Xoshiro256PlusPlus, is_complete: bool) -> Nfa {
    let num_states = rng.random_range(1..12);
    let mut dfa = Nfa::with_states(num_states);
    dfa.initial.insert(state(rng, num_states));

    for source in 0..num_states {
        for symbol in 0..3 {
            if is_complete || rng.random_bool(0.6) {
                let target = state(rng, num_states);
                dfa.delta
                    .insert(nth_state(source), Symbol::new(symbol), target);
            }
        }

        if rng.random_bool(0.3) {
            dfa.finals.insert(nth_state(source));
        }
    }

    dfa
}

/// Takes the targets away from some keys, which only the C++ API can do.
pub(crate) fn take_targets(rng: &mut Xoshiro256PlusPlus, delta: &mut Delta) {
    for post in delta.posts_mut() {
        for index in 0..post.len() {
            if rng.random_bool(0.3) {
                let without_targets = Entry::new(post[index].key());
                post.remove_range(index..index + 1);
                post.insert_at(index, without_targets);
            }
        }
    }
}

/// A word over `symbols`.
pub(crate) fn word(rng: &mut Xoshiro256PlusPlus, symbols: &[Symbol], max_len: usize) -> Word {
    let len = rng.random_range(0..=max_len);

    (0..len)
        .map(|_| symbols[rng.random_range(0..symbols.len())])
        .collect()
}

/// A formula in random parentheses over `symbols` with their values, where the bit `i` of a value is that for the
/// vector `i`. The number is the value of the formula.
pub(crate) fn formula(
    rng: &mut Xoshiro256PlusPlus,
    symbols: &[(&str, u16)],
    depth: usize,
) -> (String, u16) {
    if depth == 0 || rng.random_ratio(1, 4) {
        let &(name, values) = symbols.choose(rng).unwrap();
        return (name.to_owned(), values);
    }

    let (lhs, lhs_values) = formula(rng, symbols, depth - 1);
    let (rhs, rhs_values) = formula(rng, symbols, depth - 1);

    match rng.random_range(0..3) {
        0 => (format!("!({lhs})"), !lhs_values),
        1 => (format!("({lhs}) & ({rhs})"), lhs_values & rhs_values),
        _ => (format!("(({lhs}) | ({rhs}))"), lhs_values | rhs_values),
    }
}

/// One of the symbols 0, 1, `DONT_CARE` and `EPSILON`.
pub(crate) fn tape_symbol(rng: &mut Xoshiro256PlusPlus) -> Symbol {
    let symbols = [
        Symbol::new(0),
        Symbol::new(1),
        Symbol::DONT_CARE,
        Symbol::EPSILON,
    ];

    symbols[rng.random_range(0..symbols.len())]
}

/// A transducer with jumps, with `EPSILON` and `DONT_CARE` and with initial and final states on level 0 only.
pub(crate) fn nft(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Nft {
    transducer(rng, num_levels, tape_symbol)
}

pub(crate) fn nfts(count: u64, num_levels: usize) -> impl Iterator<Item = Nft> {
    (0..count).map(move |seed| nft(&mut Xoshiro256PlusPlus::seed_from_u64(seed), num_levels))
}

/// An interval of symbols below 3, `DONT_CARE` or `EPSILON`.
pub(crate) fn interval(rng: &mut Xoshiro256PlusPlus) -> Interval {
    match rng.random_range(0..6) {
        0 => Symbol::DONT_CARE.into(),
        1 => Interval::EPSILON,
        _ => {
            let start = rng.random_range(0..3);
            crate::interval(start, rng.random_range(start..3))
        }
    }
}

/// A transducer with jumps whose keys come from `key`, with initial and final states on level 0 only.
pub(crate) fn transducer<K: Key>(
    rng: &mut Xoshiro256PlusPlus,
    num_levels: usize,
    mut key: impl FnMut(&mut Xoshiro256PlusPlus) -> K,
) -> Transducer<K> {
    let num_states = rng.random_range(1..9);
    let max_level = u32::try_from(num_levels).unwrap();

    let mut levels = (0..num_states)
        .map(|_| Level::new(rng.random_range(0..max_level)))
        .collect::<Vec<_>>();

    // The greatest initial or final state can be one without transitions.
    let mut automaton = if rng.random_bool(0.5) {
        Automaton::with_states(num_states)
    } else {
        Automaton::new()
    };

    for _ in 0..rng.random_range(0..3 * num_states) {
        let [source, target] = [(); 2].map(|()| rng.random_range(0..num_states));
        let key = key(rng);

        if levels[source].can_lead_to(levels[target]) {
            automaton
                .delta
                .insert(nth_state(source), key, nth_state(target));
        }
    }

    for states in [&mut automaton.initial, &mut automaton.finals] {
        for _ in 0..rng.random_range(0..4) {
            let state = rng.random_range(0..num_states);

            if levels[state] == Level::ZERO {
                states.insert(nth_state(state));
            }
        }
    }

    levels.truncate(automaton.num_states());

    Transducer::new(automaton, Levels::new(num_levels, levels)).unwrap()
}
