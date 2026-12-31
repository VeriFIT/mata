//! Complementation, and automata with a transition under every symbol, which it needs.
//!
//! A complement is a DFA with a transition under every symbol, in which the final states are exchanged for the others.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::mem;

use thiserror::Error;

use super::{Determinization, Epsilon, Minimization, MinimizationOptions};
use crate::delta::{Entry, Post, difference, in_order};
use crate::{
    Automaton, IntervalNfa, IntervalSet, Key, LimitExceeded, Limits, Nfa, Renaming, State, Symbol,
};

/// An algorithm for the complement of a language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Complementation {
    /// Determinizes the automaton and removes the useless states before the final states are exchanged for the others.
    /// This is the default.
    #[default]
    Classical,
    /// Starts from the minimal DFA by the [algorithm of Brzozowski](Minimization::Brzozowski). It takes more time, but
    /// the result is small.
    Brzozowski,
}

/// How a language is complemented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ComplementOptions {
    /// The algorithm.
    pub algorithm: Complementation,
    /// Which transitions read nothing. The complement leaves their symbols out.
    pub epsilon: Epsilon,
}

impl Nfa {
    /// A deterministic automaton for the words over `symbols` that this one does not accept.
    ///
    /// The result has a transition under each of the symbols from every state. Useless states of this automaton do not
    /// make it larger.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // All words over a and b but the word a.
    /// let complement = Nfa::from_word(b"a").complement(b"ab");
    /// assert!(!complement.accepts(b"a"));
    /// assert!(complement.accepts(b""));
    /// assert!(complement.accepts(b"ab"));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement(&self, symbols: impl IntoIterator<Item: Into<Symbol>>) -> Nfa {
        self.complement_with(symbols, ComplementOptions::default())
    }

    /// Does the same as [`complement`](Automaton::complement) with the given options.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement_with(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        options: ComplementOptions,
    ) -> Nfa {
        let symbols = options.epsilon.letters_in(symbols);
        complement(self.without_epsilon(options.epsilon), &symbols, options)
    }

    /// The result of [`complement_with`](Automaton::complement_with), built in place if this automaton is deterministic
    /// and the algorithm the classical one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn into_complement(
        mut self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        options: ComplementOptions,
    ) -> Nfa {
        let symbols = options.epsilon.letters_in(symbols);
        self.drop_epsilon(options.epsilon);

        complement(Cow::Owned(self), &symbols, options)
    }

    /// Does the same as [`complement`](Automaton::complement), but gives up if the result or a DFA on the way exceeds
    /// one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn complement_within(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        limits: &Limits,
    ) -> Result<Nfa, LimitExceeded> {
        let epsilon = Epsilon::default();
        let symbols = epsilon.letters_in(symbols);

        complement_classically(self.without_epsilon(epsilon), &symbols, limits)
    }

    /// Turns a deterministic automaton into one for the words over `symbols` that it rejects.
    ///
    /// It is [completed](Nfa::make_complete) with `sink` first. An automaton without initial states starts in the sink.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[doc(hidden)]
    pub fn complement_deterministic(&mut self, symbols: &[Symbol], sink: Option<State>) {
        self.exchange_finals(&in_order(symbols), sink);
    }
}

impl IntervalNfa {
    /// A deterministic automaton for the words over `symbols` that this one does not accept.
    ///
    /// The result has a transition under each of the symbols from every state.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa};
    ///
    /// let nfa = IntervalNfa {
    ///     delta: [(0, Interval::try_from('a'..='c')?, 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// // All words over the letters from a to z but a, b and c.
    /// let letters = Interval::try_from('a'..='z')?;
    /// let complement = nfa.complement(&[letters].into());
    /// assert!(!complement.accepts(b"b"));
    /// assert!(complement.accepts(b"d"));
    /// assert!(complement.accepts(b"bb"));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement(&self, symbols: &IntervalSet) -> IntervalNfa {
        self.complement_with(symbols, ComplementOptions::default())
    }

    /// Does the same as [`complement`](IntervalNfa::complement) with the given options.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement_with(
        &self,
        symbols: &IntervalSet,
        options: ComplementOptions,
    ) -> IntervalNfa {
        let symbols = options.epsilon.letters_in(symbols);
        complement(self.without_epsilon(options.epsilon), &symbols, options)
    }

    /// The result of [`complement_with`](IntervalNfa::complement_with), built in place if this automaton is
    /// deterministic and the algorithm the classical one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn into_complement(
        mut self,
        symbols: &IntervalSet,
        options: ComplementOptions,
    ) -> IntervalNfa {
        let symbols = options.epsilon.letters_in(symbols);
        self.drop_epsilon(options.epsilon);

        complement(Cow::Owned(self), &symbols, options)
    }

    /// Does the same as [`complement`](IntervalNfa::complement), but gives up if the result or a DFA on the way exceeds
    /// one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn complement_within(
        &self,
        symbols: &IntervalSet,
        limits: &Limits,
    ) -> Result<IntervalNfa, LimitExceeded> {
        let epsilon = Epsilon::default();
        let symbols = epsilon.letters_in(symbols);

        complement_classically(self.without_epsilon(epsilon), &symbols, limits)
    }

    /// Turns a deterministic automaton into one for the words over `symbols` that it rejects.
    ///
    /// It is [completed](IntervalNfa::make_complete) with `sink` first. An automaton without initial states starts in
    /// the sink.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[doc(hidden)]
    pub fn complement_deterministic(&mut self, symbols: &IntervalSet, sink: Option<State>) {
        self.exchange_finals(symbols, sink);
    }
}

/// Error of a check for completeness when a reachable state reads a symbol that is not one of the given ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("is_complete: encountered a symbol that is not in the provided alphabet")]
pub struct UnknownSymbol {
    /// The symbol.
    pub symbol: Symbol,
}

impl Nfa {
    /// Whether every reachable state has a transition under each of `symbols`.
    ///
    /// # Errors
    ///
    /// [`UnknownSymbol`] if the search meets a transition under another symbol.
    pub fn is_complete(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<bool, UnknownSymbol> {
        self.is_complete_over(&in_order(symbols))
    }

    /// Adds a transition to `sink` wherever a state has none under one of `symbols`.
    ///
    /// The result is `sink`, by default a new state, or `None` if no state misses a transition. A new sink gets
    /// transitions to itself under all symbols.
    ///
    /// ```
    /// use mata_core::{Nfa, State};
    ///
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.delta.insert(0, b'a', 0);
    ///
    /// let sink = State::from(1);
    /// assert_eq!(nfa.make_complete(b"ab", None), Some(sink));
    /// assert_eq!(nfa.delta[0].targets(b'b'), [sink]);
    /// assert_eq!(nfa.is_complete(b"ab"), Ok(true));
    /// assert_eq!(nfa.make_complete(b"ab", None), None);
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete(
        &mut self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        sink: Option<State>,
    ) -> Option<State> {
        self.complete_over(&in_order(symbols), sink)
    }
}

impl IntervalNfa {
    /// Whether every reachable state has a transition under each of `symbols`.
    ///
    /// # Errors
    ///
    /// [`UnknownSymbol`] if the search meets a transition under another symbol.
    pub fn is_complete(&self, symbols: &IntervalSet) -> Result<bool, UnknownSymbol> {
        self.is_complete_over(symbols)
    }

    /// Adds a transition to `sink` wherever a state has none under one of `symbols`.
    ///
    /// The result is `sink`, by default a new state, or `None` if no state misses a transition. A new sink gets
    /// transitions to itself under all symbols.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, IntervalSet, State};
    ///
    /// let mut nfa = IntervalNfa::new();
    /// nfa.initial.insert(0);
    /// nfa.delta.insert(0, Interval::try_from('a'..='c')?, 0);
    ///
    /// let letters = IntervalSet::from([Interval::try_from('a'..='z')?]);
    /// let sink = State::from(1);
    /// assert_eq!(nfa.make_complete(&letters, None), Some(sink));
    /// assert_eq!(nfa.delta[0].targets('d'), [sink]);
    /// assert_eq!(nfa.is_complete(&letters), Ok(true));
    /// assert_eq!(nfa.make_complete(&letters, None), None);
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete(&mut self, symbols: &IntervalSet, sink: Option<State>) -> Option<State> {
        self.complete_over(symbols, sink)
    }
}

impl<K: Key> Automaton<K> {
    /// Turns a deterministic automaton into one for the words over the sorted `symbols` that it rejects, where the
    /// missing transitions lead to `sink`, by default a new state. An automaton without initial states starts in the
    /// sink.
    fn exchange_finals(&mut self, symbols: &[K], sink: Option<State>) {
        let sink = sink.unwrap_or_else(|| State::from_index(self.num_states()));

        if self.initial.is_empty() {
            self.initial.insert(sink);
        }

        self.complete_over(symbols, Some(sink));

        for state in self.states() {
            if !self.finals.remove(state) {
                self.finals.insert(state);
            }
        }
    }

    /// Removes the transitions under all symbols but the sorted `symbols`.
    pub(super) fn keep_symbols(&mut self, symbols: &[K]) {
        let is_kept = |key: K| key.parts_in(Some(symbols)).next() == Some(key);

        if self.delta.used_keys().iter().copied().all(is_kept) {
            return;
        }

        for post in self.delta.posts_mut() {
            if post.iter().map(Entry::key).all(is_kept) {
                continue;
            }

            for entry in mem::take(post) {
                for part in entry.key().parts_in(Some(symbols)) {
                    post.push(entry.with_key(part));
                }
            }
        }
    }
}

/// The complement over the sorted `symbols` of an automaton that has no transitions which read nothing any more.
fn complement<K: Key>(
    automaton: Cow<'_, Automaton<K>>,
    symbols: &[K],
    options: ComplementOptions,
) -> Automaton<K> {
    match options.algorithm {
        Complementation::Classical => {
            Limits::unlimited(|limits| complement_classically(automaton, symbols, limits))
        }
        Complementation::Brzozowski => {
            let mut dfa = automaton.minimize_with(MinimizationOptions {
                algorithm: Minimization::Brzozowski,
                epsilon: Epsilon::Symbol,
            });

            dfa.keep_symbols(symbols);

            // The only state of the DFA for the empty language is a sink already.
            let sink = match *dfa.initial {
                [initial] if dfa.finals.is_empty() => Some(initial),
                _ => None,
            };

            dfa.exchange_finals(symbols, sink);

            dfa
        }
    }
}

/// The complement over the sorted `symbols` by the [classical algorithm](Complementation::Classical), within `limits`.
fn complement_classically<K: Key>(
    automaton: Cow<'_, Automaton<K>>,
    symbols: &[K],
    limits: &Limits,
) -> Result<Automaton<K>, LimitExceeded> {
    let mut dfa = if automaton.is_deterministic() {
        let mut dfa = automaton.into_owned();
        dfa.keep_symbols(symbols);
        dfa.trim();

        dfa
    } else {
        let options = Determinization {
            symbols: Some(symbols),
            ..Determinization::over_symbols()
        };

        // A run reaches all states of the result.
        let mut dfa = automaton.determinize_limited(options, limits)?;
        dfa.rename(&Renaming::keeping(&dfa.terminating_marks(&dfa.finals)));

        dfa
    };

    // Every state gets a transition under each of the symbols, and intervals do not join over a gap between two of
    // them.
    let num_states = dfa.num_states();
    limits.check_size(num_states, num_states.saturating_mul(symbols.len()))?;

    dfa.exchange_finals(symbols, None);
    dfa.check_limits(limits)?;

    Ok(dfa)
}

impl<K: Key> Automaton<K> {
    /// Whether every reachable state has a transition under each of the sorted `symbols` and under no others.
    pub(super) fn is_complete_over(&self, symbols: &[K]) -> Result<bool, UnknownSymbol> {
        self.all_reachable_posts(|post| {
            check_known(post.iter().map(Entry::key), symbols)?;
            Ok(post.covers(symbols))
        })
    }

    /// Whether `holds` for the posts of all reachable states, which are visited breadth-first until it fails.
    pub(crate) fn all_reachable_posts<E>(
        &self,
        mut holds: impl FnMut(&Post<K>) -> Result<bool, E>,
    ) -> Result<bool, E> {
        let mut is_reached = vec![false; self.num_states()];
        let mut queue = VecDeque::from(self.initial.to_vec());

        for &state in &queue {
            is_reached[state] = true;
        }

        while let Some(state) = queue.pop_front() {
            let post = &self.delta[state];

            if !holds(post)? {
                return Ok(false);
            }

            for target in post.successors() {
                // The C++ API can add targets past the last state. The search ends there, so they need no mark.
                if let Some(is_reached) = is_reached.get_mut(target.index())
                    && mem::replace(is_reached, true)
                {
                    continue;
                }

                queue.push_back(target);
            }
        }

        Ok(true)
    }

    /// Adds a transition to `sink` wherever a state has none under one of the sorted `symbols`.
    ///
    /// The result is `sink`, by default a new state, or nothing if no state misses a transition.
    fn complete_over(&mut self, symbols: &[K], sink: Option<State>) -> Option<State> {
        let num_states = self.num_states();
        let first = self
            .states()
            .position(|state| !self.delta[state].covers(symbols))?;

        let sink = sink.unwrap_or_else(|| State::from_index(num_states));
        self.delta.allocate(num_states.max(sink.index() + 1));
        let posts = self.delta.posts_mut();

        for post in &mut posts[first..num_states] {
            post.complete(symbols, sink);
        }

        if sink.index() >= num_states {
            posts[sink].complete(symbols, sink);
        }

        Some(sink)
    }
}

/// Checks that `keys` have only some of `symbols`. Both are sorted.
pub(crate) fn check_known<K: Key>(
    keys: impl Iterator<Item = K>,
    symbols: &[K],
) -> Result<(), UnknownSymbol> {
    match difference(keys, symbols.iter().copied()).next() {
        Some(unknown) => Err(UnknownSymbol {
            symbol: unknown.first_symbol(),
        }),
        None => Ok(()),
    }
}
