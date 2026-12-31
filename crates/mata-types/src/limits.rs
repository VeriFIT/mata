//! Limits on results that can be much larger than the automata that they come from.

use std::ops::ControlFlow;

use crate::State;

/// Error from an operation that stopped at one of its [`Limits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum LimitExceeded {
    /// An automaton would have more than `max_states` states, see [`max_states`](Limits::max_states).
    #[error("the automaton would have more than {max_states} states")]
    States {
        /// The limit.
        max_states: usize,
    },
    /// An automaton would have more than `max_transitions` transitions, see
    /// [`max_transitions`](Limits::max_transitions).
    #[error("the automaton would have more than {max_transitions} transitions")]
    Transitions {
        /// The limit.
        max_transitions: usize,
    },
    /// A tree would have more than `max_nodes` nodes, see [`max_nodes`](Limits::max_nodes).
    #[error("the tree would have more than {max_nodes} nodes")]
    Nodes {
        /// The limit.
        max_nodes: usize,
    },
}

/// Limits that stop an operation before its result grows too big, for example on untrusted input.
///
/// The methods whose names end in `_within` take them. They do the same as the methods without that ending, but give up
/// with [`LimitExceeded`] at the first limit that they would exceed. The limits hold for the result, and for each
/// deterministic automaton that the operation builds on the way.
///
/// ```
/// use mata_types::Limits;
///
/// // At most 1000 states and 10000 transitions, and trees of any size.
/// let limits = Limits::new().max_states(1000).max_transitions(10_000);
/// assert_ne!(limits, Limits::default());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Limits {
    states: usize,
    transitions: usize,
    nodes: usize,
}

impl Limits {
    /// For the forms of operations that take no limits.
    #[doc(hidden)]
    pub const NONE: Limits = Limits {
        states: usize::MAX,
        transitions: usize::MAX,
        nodes: usize::MAX,
    };

    /// The result of `operation` without limits, for the form of an operation that takes none.
    #[doc(hidden)]
    pub fn unlimited<T>(operation: impl FnOnce(&Limits) -> Result<T, LimitExceeded>) -> T {
        operation(&Limits::NONE).expect("there is no limit")
    }

    /// No limits but that an automaton stays below [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub const fn new() -> Limits {
        Limits {
            states: State::MAX_STATES - 1,
            ..Limits::NONE
        }
    }

    /// At most `max_states` states in an automaton.
    #[must_use]
    pub const fn max_states(mut self, max_states: usize) -> Limits {
        self.states = if max_states < State::MAX_STATES {
            max_states
        } else {
            State::MAX_STATES - 1
        };

        self
    }

    /// At most `max_transitions` transitions in an automaton, which are the rules of a tree automaton.
    #[must_use]
    pub const fn max_transitions(mut self, max_transitions: usize) -> Limits {
        self.transitions = max_transitions;
        self
    }

    /// At most `max_nodes` nodes in a tree.
    #[must_use]
    pub const fn max_nodes(mut self, max_nodes: usize) -> Limits {
        self.nodes = max_nodes;
        self
    }

    /// The most states that an automaton within the limits has, if a transition leads to every state but `num_initial`
    /// ones.
    #[doc(hidden)]
    #[must_use]
    pub fn most_states(&self, num_initial: usize) -> usize {
        self.states
            .min(self.transitions.saturating_add(num_initial))
    }

    /// Whether to go on with a construction with one initial state that has added `state`, and a transition to it.
    #[doc(hidden)]
    pub fn after(&self, state: State) -> ControlFlow<()> {
        if state.index() < self.most_states(1) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    }

    /// Whether the number of transitions has a limit, so that a caller need not count them if not.
    #[doc(hidden)]
    #[must_use]
    pub fn has_max_transitions(&self) -> bool {
        self.transitions != usize::MAX
    }

    #[doc(hidden)]
    pub fn check_size(
        &self,
        num_states: usize,
        num_transitions: usize,
    ) -> Result<(), LimitExceeded> {
        if num_states > self.states {
            let max_states = self.states;
            return Err(LimitExceeded::States { max_states });
        }

        if num_transitions > self.transitions {
            let max_transitions = self.transitions;
            return Err(LimitExceeded::Transitions { max_transitions });
        }

        Ok(())
    }

    /// Checks a construction with `num_states` states so far, where a transition leads to every one but `num_initial`.
    #[doc(hidden)]
    pub fn check_construction(
        &self,
        num_states: usize,
        num_initial: usize,
    ) -> Result<(), LimitExceeded> {
        self.check_size(num_states, num_states.saturating_sub(num_initial))
    }

    /// Checks a word of `len` symbols, which counts as the path that reads it.
    #[doc(hidden)]
    pub fn check_word(&self, len: usize) -> Result<(), LimitExceeded> {
        self.check_size(len.saturating_add(1), len)
    }

    /// All of `nodes`, unless there are more than the limit allows.
    #[doc(hidden)]
    pub fn collect_nodes<T>(
        &self,
        mut nodes: impl Iterator<Item = T>,
    ) -> Result<Vec<T>, LimitExceeded> {
        let max_nodes = self.nodes;
        let collected = nodes.by_ref().take(max_nodes).collect();

        if nodes.next().is_some() {
            return Err(LimitExceeded::Nodes { max_nodes });
        }

        Ok(collected)
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::new()
    }
}

/// Error from an attempt that gave up at a limit of its own, after which the caller goes on in another way.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitReached;
