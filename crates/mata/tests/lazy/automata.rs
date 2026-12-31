//! Small Mata automata and transducers shared by `port` and `regressions`.

use mata::{Level, Levels, Nfa, Nft, Symbol};

use crate::common::{nfa, state};

/// A transducer with level-0 states `0..num_states` and one transition per `(source, symbols, target)`.
pub(crate) fn nft(
    num_levels: usize,
    num_states: u32,
    initial: &[u32],
    finals: &[u32],
    moves: &[(u32, &[Symbol], u32)],
) -> Nft {
    let levels = Levels::new(num_levels, (0..num_states).map(|_| Level::ZERO));
    let mut nft = Nft::new(nfa(num_states, initial, finals, &[]), levels).expect("a level");

    for &(source, symbols, target) in moves {
        nft.insert_transition(state(source), symbols, state(target))
            .expect("a symbol for each level");
    }

    nft
}

/// The language `{symbol}`.
pub(crate) fn single(symbol: Symbol) -> Nfa {
    nfa(2, &[0], &[1], &[(0, symbol, 1)])
}

/// The language `symbol*`.
pub(crate) fn star(symbol: Symbol) -> Nfa {
    nfa(1, &[0], &[0], &[(0, symbol, 0)])
}

/// The relation that holds only the tuple `symbols`, one symbol per tape.
pub(crate) fn tuple(symbols: &[Symbol]) -> Nft {
    nft(symbols.len(), 2, &[0], &[1], &[(0, symbols, 1)])
}
