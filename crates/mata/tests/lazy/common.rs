//! The NFA builder of the tests over Mata leaves.

use mata::{Nfa, State, Symbol, Transition};

/// The state with the number `index`.
pub(crate) fn state(index: u32) -> State {
    State::new(index as usize).expect("a small number")
}

/// An NFA with states `0..num_states` and one transition per `(source, symbol, target)`.
pub(crate) fn nfa(
    num_states: u32,
    initial: &[u32],
    finals: &[u32],
    moves: &[(u32, Symbol, u32)],
) -> Nfa {
    let mut nfa = Nfa::with_states(num_states as usize);
    nfa.initial = initial.iter().copied().map(state).collect();
    nfa.finals = finals.iter().copied().map(state).collect();
    let transitions = moves
        .iter()
        .map(|&(source, symbol, target)| Transition::new(state(source), symbol, state(target)));

    nfa.delta.extend(transitions);

    nfa
}
