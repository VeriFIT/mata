//! From an automaton over bytes to one over code points.
//!
//! The states of the result are those of the automaton. From each state that a run can be in at the start of a code
//! point, the [`Decoder`] follows the sequences of bytes to their ends and adds a transition for each code point.

use std::borrow::Cow;
use std::mem;

use mata_types::collections::Visited;
use thiserror::Error;

use super::Frontier;
use crate::delta::Post;
use crate::{Delta, IntervalNfa, LimitExceeded, Limits, Nfa, State, Symbol};

/// The moves of a state are sorted when there are more than this and twice as many as after the last time.
const MIN_REPEATED: usize = 1 << 18;

/// Error of decoding an automaton when a run reads a symbol that cannot be at its place in UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DecodeError {
    /// A symbol that is no byte.
    #[error(
        "decode_utf8: state {} reads symbol {}, which is not a byte",
        .state.index(),
        .symbol.value()
    )]
    Symbol {
        /// The state that reads it.
        state: State,
        /// The symbol.
        symbol: Symbol,
    },
    /// A byte that does not start the sequence of a code point, but has to.
    #[error(
        "decode_utf8: state {} reads byte {byte}, which does not start a UTF-8 sequence",
        .state.index()
    )]
    Start {
        /// The state that reads it.
        state: State,
        /// The byte.
        byte: Symbol,
    },
    /// A byte that does not continue the sequence of a code point, but has to.
    #[error(
        "decode_utf8: state {} reads byte {byte}, which does not continue a UTF-8 sequence",
        .state.index()
    )]
    Continuation {
        /// The state that reads it.
        state: State,
        /// The byte.
        byte: Symbol,
    },
    /// The result would be too large, which only [`decode_utf8_within`](Nfa::decode_utf8_within) finds.
    #[error(transparent)]
    TooLarge(#[from] LimitExceeded),
}

/// The first bytes of a code point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Prefix {
    /// The bits of the code point that these bytes hold.
    bits: u32,
    num_missing: u32,
    /// The least code point that takes so many bytes.
    least: u32,
}

impl Prefix {
    /// The prefix with the byte `first`, which `state` reads.
    fn new(state: State, first: Symbol) -> Result<Prefix, DecodeError> {
        let (bits, num_missing, least) = match first.value() {
            0..0x80 => unreachable!("a symbol of one byte stands for itself"),
            byte @ 0xC0..0xE0 => (byte & 0x1F, 1, 0x80),
            byte @ 0xE0..0xF0 => (byte & 0x0F, 2, 0x800),
            byte @ 0xF0..0xF8 => (byte & 0x07, 3, 0x1_0000),
            0x80..0x100 => return Err(DecodeError::Start { state, byte: first }),
            _ => {
                return Err(DecodeError::Symbol {
                    state,
                    symbol: first,
                });
            }
        };

        Ok(Prefix {
            bits,
            num_missing,
            least,
        })
    }

    /// This prefix and the byte `next`, which `state` reads.
    fn followed_by(self, state: State, next: Symbol) -> Result<Prefix, DecodeError> {
        match next.value() {
            byte @ 0x80..0xC0 => Ok(Prefix {
                bits: self.bits << 6 | byte & 0x3F,
                num_missing: self.num_missing - 1,
                ..self
            }),
            0..0x100 => Err(DecodeError::Continuation { state, byte: next }),
            _ => Err(DecodeError::Symbol {
                state,
                symbol: next,
            }),
        }
    }
}

/// The automaton over code points while it is built.
struct Decoder<'a> {
    nfa: &'a Nfa,
    limits: &'a Limits,
    is_reached: Vec<bool>,
    /// The reached states whose transitions are not there yet.
    stack: Vec<State>,
    /// The transitions of the current state so far.
    moves: Vec<(Symbol, State)>,
    /// The number of moves above which those that repeat are removed.
    max_moves: usize,
    /// The number of transitions of the states that are done, if a limit needs it.
    num_transitions: usize,
}

impl<'a> Decoder<'a> {
    fn new(nfa: &'a Nfa, limits: &'a Limits) -> Decoder<'a> {
        Decoder {
            nfa,
            limits,
            is_reached: vec![false; nfa.num_states()],
            stack: Vec::new(),
            moves: Vec::new(),
            max_moves: MIN_REPEATED,
            num_transitions: 0,
        }
    }

    fn run(mut self) -> Result<Nfa, DecodeError> {
        let mut delta = Delta::with_states(self.nfa.num_states());
        let mut targets = Vec::new();

        for &state in &self.nfa.initial {
            self.reach(state);
        }

        while let Some(state) = self.stack.pop() {
            for entry in &self.nfa.delta[state] {
                // A symbol of one byte stands for itself.
                if entry.key().is_epsilon() || entry.key().value() < 0x80 {
                    self.add(entry.key(), entry.targets())?;
                } else {
                    let prefix = Prefix::new(state, entry.key())?;
                    self.decode_from(prefix, entry.targets(), &mut Visited::new())?;
                }
            }

            self.moves.sort_unstable();
            let post = Post::from_sorted_moves_with(&self.moves, &mut targets);
            self.moves.clear();

            if *self.limits != Limits::NONE {
                self.num_transitions += post.num_transitions();
                self.limits.check_size(0, self.num_transitions)?;
            }

            delta.posts_mut()[state] = post;
        }

        Ok(self.nfa.with_delta(delta))
    }

    /// Adds the transitions under every code point that starts with `prefix` and goes on in one of `states`. Leaves out
    /// states that another way with this prefix has visited.
    fn decode_from(
        &mut self,
        prefix: Prefix,
        states: &[State],
        visited: &mut Visited<(Prefix, State)>,
    ) -> Result<(), DecodeError> {
        if prefix.num_missing == 0 {
            if (prefix.least..=0x10_FFFF).contains(&prefix.bits) {
                self.add(Symbol::new(prefix.bits), states)?;
            }

            return Ok(());
        }

        for &state in &*self.with_epsilon_targets(states) {
            if !visited.insert((prefix, state)) {
                continue;
            }

            for entry in &self.nfa.delta[state] {
                if !entry.key().is_epsilon() {
                    let prefix = prefix.followed_by(state, entry.key())?;
                    self.decode_from(prefix, entry.targets(), visited)?;
                }
            }
        }

        Ok(())
    }

    fn with_epsilon_targets<'b>(&self, states: &'b [State]) -> Cow<'b, [State]> {
        let has_epsilon = |&state: &State| self.nfa.delta[state].has_epsilon();

        if states.iter().any(has_epsilon) {
            let mut closure = Frontier::new();
            closure.start(states);
            closure.close(self.nfa, [Symbol::EPSILON]);

            closure.to_vec().into()
        } else {
            states.into()
        }
    }

    /// Adds transitions from the current state.
    fn add(&mut self, symbol: Symbol, targets: &[State]) -> Result<(), LimitExceeded> {
        for &target in targets {
            self.moves.push((symbol, target));
            self.reach(target);
        }

        // Many ways can read the same code point and end in the same state.
        if self.moves.len() > self.max_moves {
            self.remove_repeated()?;
        }

        Ok(())
    }

    #[cold]
    fn remove_repeated(&mut self) -> Result<(), LimitExceeded> {
        self.moves.sort_unstable();
        self.moves.dedup();
        self.max_moves = MIN_REPEATED.max(2 * self.moves.len());

        self.limits
            .check_size(0, self.num_transitions + self.moves.len())
    }

    /// Puts `state` on the stack if it is new.
    fn reach(&mut self, state: State) {
        // The C++ API can add targets past the last state, which have no transitions.
        if let Some(is_reached) = self.is_reached.get_mut(state.index())
            && !mem::replace(is_reached, true)
        {
            self.stack.push(state);
        }
    }
}

impl Nfa {
    /// The automaton that reads code points where this one reads their bytes in UTF-8.
    ///
    /// It has the same states, and only those that its runs reach have transitions. Transitions under
    /// [`EPSILON`](Symbol::EPSILON) stay, even those between the bytes of a sequence. Sequences that are longer than
    /// their code points need and those of numbers above U+10FFFF are left out.
    ///
    /// # Errors
    ///
    /// A [`DecodeError`] if a run reads anything but such sequences.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The Greek letter alpha is U+03B1 and has two bytes.
    /// let bytes = "\u{3b1}".as_bytes();
    /// assert_eq!(bytes.len(), 2);
    ///
    /// let decoded = Nfa::from_word(bytes).decode_utf8()?;
    /// assert!(decoded.accepts("\u{3b1}".chars()));
    /// # Ok::<(), mata_core::nfa::DecodeError>(())
    /// ```
    pub fn decode_utf8(&self) -> Result<Nfa, DecodeError> {
        self.decode_utf8_within(&Limits::NONE)
    }

    /// Does the same as [`decode_utf8`](Nfa::decode_utf8), but gives up if the result exceeds one of `limits`.
    ///
    /// A few states with transitions under all bytes can give a transition for every code point.
    ///
    /// # Errors
    ///
    /// The errors of `decode_utf8`, and [`TooLarge`](DecodeError::TooLarge) if there would be more states or
    /// transitions than `limits` allow.
    pub fn decode_utf8_within(&self, limits: &Limits) -> Result<Nfa, DecodeError> {
        limits.check_size(self.num_states(), 0)?;
        Decoder::new(self, limits).run()
    }
}

impl IntervalNfa {
    /// The automaton that reads code points where this one reads their bytes in UTF-8.
    ///
    /// It works like [`decode_utf8`](Nfa::decode_utf8) of an automaton over symbols.
    ///
    /// # Errors
    ///
    /// A [`DecodeError`] if there is a symbol that is no byte, or if a run reads anything but sequences of UTF-8.
    pub fn decode_utf8(&self) -> Result<IntervalNfa, DecodeError> {
        self.decode_utf8_within(&Limits::NONE)
    }

    /// Does the same as [`decode_utf8`](IntervalNfa::decode_utf8), but gives up if the result exceeds one of `limits`,
    /// where a transition counts for every code point of its interval.
    ///
    /// # Errors
    ///
    /// The errors of `decode_utf8`, and [`TooLarge`](DecodeError::TooLarge) if there would be more states or
    /// transitions than `limits` allow.
    pub fn decode_utf8_within(&self, limits: &Limits) -> Result<IntervalNfa, DecodeError> {
        let last_byte = Symbol::new(0xFF);
        let mut transitions = self.delta.transitions().map(|t| (t.source, t.symbol.end()));
        let is_too_large =
            |&(_, symbol): &(State, Symbol)| symbol > last_byte && !symbol.is_epsilon();

        if let Some((state, symbol)) = transitions.find(is_too_large) {
            return Err(DecodeError::Symbol { state, symbol });
        }

        self.to_nfa()
            .decode_utf8_within(limits)
            .map(|decoded| (&decoded).into())
    }
}
