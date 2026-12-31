//! Finite automata over symbols or intervals.
//!
//! An [`Nfa`] reads symbols. An [`IntervalNfa`] reads intervals of them, so one transition can stand for many symbols.
//! Both are an [`Automaton`], which can be deterministic or not. Its page lists the
//! [methods by task](Automaton#methods-by-task).
//!
//! ```
//! use mata_core::Nfa;
//!
//! // The words over a and b with an a, and those that end with b.
//! let some_a = Nfa {
//!     delta: [(0, b'b', 0), (0, b'a', 1), (1, b'a', 1), (1, b'b', 1)].into(),
//!     initial: [0].into(),
//!     finals: [1].into(),
//! };
//!
//! let last_b = Nfa {
//!     delta: [(0, b'a', 0), (0, b'b', 0), (0, b'b', 1)].into(),
//!     initial: [0].into(),
//!     finals: [1].into(),
//! };
//!
//! let both = &some_a & &last_b;
//! assert!(both.accepts(b"bab"));
//! assert!(both.is_included_in(&some_a));
//! assert_eq!(both.minimize().num_states(), 3);
//!
//! // The words without an a are those over b.
//! assert!(some_a.complement(b"ab").is_equivalent_to(&Nfa::universal(b"b")));
//! ```
//!
//! # Numbers of states
//!
//! An edit in place keeps the numbers or returns a [`Renaming`]. A function that builds a new automaton promises its
//! language, or the words that it relates, and the form that its docs name, such as deterministic or minimal. It does
//! not promise the numbers of the states, nor the order in which an iterator gives results, unless its docs do. Both
//! are the same in every run of one version.
//!
//! # Comparison
//!
//! There are three ways in which two automata can be the same, so they have no `==`.
//!
//! | Question | Method | Time |
//! |---|---|---|
//! | the same states and transitions, with the same numbers | [`is_identical`](Automaton::is_identical) | linear |
//! | the same up to the numbers | [`is_isomorphic_to`](Automaton::is_isomorphic_to), if deterministic | linear |
//! | the same language | [`is_equivalent_to`](Automaton::is_equivalent_to) | exponential in the worst case |

mod bitvector;
mod chunk;
mod collapse;
mod complement;
mod determinize;
mod dot;
mod epsilon;
mod inclusion;
mod intervals;
mod minimize;
mod ops;
mod product;
mod random;
mod reachability;
mod reduce;
mod residual;
mod run;
mod search;
#[cfg(feature = "serde")]
mod serde;
mod text;
mod utf8;
mod words;

#[doc(hidden)]
pub use bitvector::MintermizedNfas;
pub use bitvector::{BitvectorReader, Route};
pub use collapse::{BoundedWords, Granularity, LengthCollapse, PredicateCollapse};
pub(crate) use complement::check_known;
pub use complement::{ComplementOptions, Complementation, UnknownSymbol};
pub use determinize::{
    BlockSize, Determinization, InvalidBlockSize, SubsetConstruction, SubsetReduction, Subsets,
    SubsetsIter,
};
pub use dot::DotOptions;
pub(crate) use dot::{write_graph, write_interval_graph};
pub use epsilon::Epsilon;
pub use inclusion::{Distinction, InclusionAlgorithm, InclusionOptions};
pub use intervals::AlphabetPartition;
pub(crate) use intervals::{convert, run_on_classes, with_intervals};
pub use minimize::{Minimization, MinimizationOptions, NotDeterministic};
pub use ops::{DiscoveredState, UnionError};
pub use product::Product;
pub use random::RandomShape;
#[doc(hidden)]
pub use reachability::Predecessors;
pub(crate) use reachability::SccSearch;
pub use reachability::Sccs;
pub use reduce::Direction;
pub(crate) use reduce::Keyed;
pub use residual::{ResidualConstruction, ResidualOptions};
pub use run::Frontier;
#[doc(hidden)]
pub use search::{Antichain, Macrostate, SearchNode, SetNode};
pub(crate) use search::{Step, run_to};
#[doc(hidden)]
pub use text::{Draft, write_number};
pub use text::{IntervalNfaBuilder, IntervalNfaReader, NfaBuilder, NfaReader, PrintError};
pub(crate) use text::{
    read_all, read_intervals, refuse_intervals, write_automaton, write_initial_and_finals,
    write_levels_of, write_num_levels, write_transitions,
};
pub use utf8::DecodeError;
pub use words::{EqualLengthWords, Lengths, WordOrder, Words, WordsOptions};

pub use mata_types::Distances;

use std::borrow::Cow;
use std::ops::{BitAnd, BitOr, BitOrAssign, Sub};

use mata_types::ids::OptionalState;
use thiserror::Error;

use crate::delta::{Entry, Post, PostBuilder, StateUnion};
use crate::{
    Delta, Interval, IntervalSet, Key, LimitExceeded, Limits, Renaming, SparseSet, State, Symbol,
    Transition,
};

/// Error of adding the empty word between two states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("insert_word: the word is empty")]
pub struct EmptyWord;

/// A finite automaton whose transitions carry keys of the type `K`.
///
/// The fields are public and independent of each other. The states are numbered from 0 to the largest one that
/// any field mentions.
///
/// ```
/// use mata_core::Nfa;
///
/// let nfa = Nfa {
///     delta: [(0, b'a', 1), (1, b'b', 0)].into(),
///     initial: [0].into(),
///     finals: [1].into(),
/// };
///
/// assert_eq!(nfa.num_states(), 2);
/// assert!(nfa.accepts(b"aba"));
/// ```
///
/// # Methods by task
///
/// - Make one from a [word](Automaton::from_word) or a [text](Nfa::parse), or write it down as above. The crate
///   `mata-regex` makes one from a regular expression. To build one step by step, start with [`new`](Automaton::new),
///   and use [`add_state`](Automaton::add_state) and [`insert`](Delta::insert) on the field `delta`. If the transitions
///   have formulas over bits, the module [`mintermization`](crate::mintermization) makes symbols from them.
/// - Ask it with [`accepts`](Automaton::accepts), [`is_lang_empty`](Automaton::is_lang_empty),
///   [`find_shortest_word`](Automaton::find_shortest_word) and [`words`](Nfa::words).
/// - Combine languages with [`union`](Automaton::union), [`intersection`](Automaton::intersection) and
///   [`difference`](Nfa::difference), or `|`, `&` and `-` for short, and with [`complement`](Nfa::complement) and
///   [`concat`](Automaton::concat).
/// - Compare languages with [`is_included_in`](Automaton::is_included_in) and
///   [`is_equivalent_to`](Automaton::is_equivalent_to). [`find_word_not_in`](Automaton::find_word_not_in) gives a word
///   that shows the difference, and `(&a - &b).find_shortest_word()` a shortest one.
/// - Change the form with [`determinize`](Automaton::determinize), [`minimize`](Automaton::minimize),
///   [`remove_epsilon`](Automaton::remove_epsilon) and [`trim`](Automaton::trim).
///   [`reduce_by_simulation`](Nfa::reduce_by_simulation) makes an automaton smaller that may stay nondeterministic.
/// - Give the transitions other symbols with [`map_symbols`](Nfa::map_symbols).
/// - Print it with `{}` or [`write_mata`](Nfa::write_mata) in the `.mata` format, or with
///   [`write_dot`](Nfa::write_dot) as a graph.
//
// The C++ API has the same fields in this order.
#[derive(Clone, Debug)]
#[repr(C)]
pub struct Automaton<K: Key = Symbol> {
    /// The transitions.
    pub delta: Delta<K>,
    /// The states where a run starts.
    pub initial: SparseSet,
    /// The states where a run may end.
    pub finals: SparseSet,
}

impl<K: Key> Automaton<K> {
    /// An automaton without states, which accepts nothing.
    #[must_use]
    pub const fn new() -> Automaton<K> {
        Automaton {
            delta: Delta::empty(),
            initial: SparseSet::new(),
            finals: SparseSet::new(),
        }
    }

    /// An automaton with the states `0..num_states` and nothing else.
    ///
    /// # Panics
    ///
    /// If `num_states` is above [`MAX_STATES`](State::MAX_STATES).
    #[must_use]
    pub fn with_states(num_states: usize) -> Automaton<K> {
        Automaton {
            delta: Delta::with_states(num_states),
            ..Automaton::new()
        }
    }

    /// The minimal DFA for the empty language, one initial state without transitions.
    fn empty_dfa() -> Automaton<K> {
        let mut dfa = Automaton::with_states(1);
        dfa.initial.insert(0);

        dfa
    }

    /// The automaton that accepts only `word`, along the states 0, 1, 2 and so on.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa::from_word(b"ab");
    /// assert_eq!(nfa.num_states(), 3);
    /// assert!(nfa.accepts(b"ab"));
    /// assert!(!nfa.accepts(b"a"));
    /// ```
    ///
    /// # Panics
    ///
    /// If `word` has [`MAX_STATES`](State::MAX_STATES) symbols or more.
    #[must_use]
    pub fn from_word(word: impl IntoIterator<Item: Into<Symbol>>) -> Automaton<K> {
        let word = word.into_iter();
        let mut delta = Delta::empty();
        delta.reserve(word.size_hint().0.saturating_add(1));

        for symbol in word {
            let next = State::from_index(delta.num_states() + 1);
            delta.push(Post::from_entry(Entry::with_target(
                symbol.into().into(),
                next,
            )));
        }

        let last = State::from_index(delta.num_states());
        delta.push(Post::new());

        Automaton {
            delta,
            initial: [0].into(),
            finals: [last].into(),
        }
    }

    /// The automaton with one state that accepts all words over the symbols of `keys`, and always the empty one.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, Nfa};
    ///
    /// let nfa = Nfa::universal(b"ab");
    /// assert!(nfa.is_universal(b"ab"));
    /// assert!(!nfa.is_universal(b"abc"));
    ///
    /// let words = IntervalNfa::universal([Interval::new('a', 'z')?, Interval::new('A', 'Z')?]);
    /// assert!(words.accepts("Hello".chars()));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn universal(keys: impl IntoIterator<Item: Into<K>>) -> Automaton<K> {
        let mut automaton = Automaton::with_states(1);
        automaton.initial.insert(0);
        automaton.finals.insert(0);

        let loops = keys.into_iter().map(|key| (0, key, 0));
        automaton.delta.extend(loops);

        automaton
    }

    /// The same as [`universal`](Automaton::universal). In papers, `Sigma*` is the language of all words over the
    /// alphabet `Sigma`.
    #[must_use]
    pub fn sigma_star(keys: impl IntoIterator<Item: Into<K>>) -> Automaton<K> {
        Automaton::universal(keys)
    }

    /// The number of states.
    #[inline]
    #[must_use]
    pub fn num_states(&self) -> usize {
        self.delta
            .num_states()
            .max(self.initial.domain_size())
            .max(self.finals.domain_size())
    }

    /// The states of the automaton in increasing order.
    pub fn states(&self) -> impl ExactSizeIterator<Item = State> + Clone + use<K> {
        State::first(self.num_states())
    }

    /// Adds a state without transitions and returns it.
    ///
    /// # Panics
    ///
    /// If the automaton has [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_state(&mut self) -> State {
        let state = self.num_states();
        self.delta.allocate(state + 1);

        State::from_index(state)
    }

    /// Adds a path from `source` to `target` that reads `word`, over new states.
    ///
    /// # Errors
    ///
    /// [`EmptyWord`] if there is no symbol to read.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let mut nfa = Nfa::with_states(2);
    /// nfa.insert_word(0, b"ab", 1)?;
    ///
    /// // State 2 is new.
    /// assert!(nfa.delta.contains(0, b'a', 2));
    /// assert!(nfa.delta.contains(2, b'b', 1));
    /// # Ok::<(), mata_core::nfa::EmptyWord>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_word(
        &mut self,
        source: impl Into<State>,
        word: impl IntoIterator<Item: Into<Symbol>>,
        target: impl Into<State>,
    ) -> Result<(), EmptyWord> {
        let source = source.into();
        let target = target.into();
        let mut word = word.into_iter().peekable();

        if word.peek().is_none() {
            return Err(EmptyWord);
        }

        // The states on the way come after `source` and `target`, even if these are not there yet.
        self.delta.allocate(source.max(target).index() + 1);
        let mut state = source;

        while let Some(symbol) = word.next() {
            let next = if word.peek().is_some() {
                self.add_state()
            } else {
                target
            };

            self.delta.insert(state, symbol.into(), next);
            state = next;
        }

        Ok(())
    }

    /// Adds a path from `source` to a new state that reads `word`, over new states, and returns the state at the end.
    ///
    /// # Errors
    ///
    /// [`EmptyWord`] if there is no symbol to read.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let mut nfa = Nfa::with_states(1);
    /// let end = nfa.add_word(0, b"ab")?;
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(end);
    ///
    /// assert!(nfa.accepts(b"ab"));
    /// # Ok::<(), mata_core::nfa::EmptyWord>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_word(
        &mut self,
        source: impl Into<State>,
        word: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<State, EmptyWord> {
        let source = source.into();
        let mut word = word.into_iter().peekable();

        if word.peek().is_none() {
            return Err(EmptyWord);
        }

        // The end comes after `source`, even if this one is not there yet.
        self.delta.allocate(source.index() + 1);
        let target = self.add_state();
        self.insert_word(source, word, target)?;

        Ok(target)
    }
}

/// Pairs of the states of two automata, in which every state is at most once.
struct Pairs {
    of_left: Vec<OptionalState>,
    of_right: Vec<OptionalState>,
    /// Those whose transitions are still to compare.
    stack: Vec<(State, State)>,
}

impl Pairs {
    /// Adds a pair unless one of its states has another partner. Returns whether the pair is there now.
    fn join(&mut self, left: State, right: State) -> bool {
        match (self.of_left[left].get(), self.of_right[right].get()) {
            (None, None) => {
                self.of_left[left] = right.into();
                self.of_right[right] = left.into();
                self.stack.push((left, right));

                true
            }
            (partner, _) => partner == Some(right),
        }
    }
}

impl<K: Key> Automaton<K> {
    /// Whether the two automata have the same transitions, initial and final states with the same numbers.
    ///
    /// States without transitions that are neither initial nor final may be missing in one of them.
    #[must_use]
    pub fn is_identical(&self, other: &Automaton<K>) -> bool {
        self.initial == other.initial && self.finals == other.finals && self.delta == other.delta
    }

    /// Whether the two automata are the same up to the numbers of their states.
    ///
    /// It takes linear time and ignores the states that no run reaches. [`EPSILON`](crate::Symbol::EPSILON) is a symbol
    /// like the others here.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::nfa::NotDeterministic;
    ///
    /// let nfa = Nfa::from_word(b"ab");
    /// let renumbered = Nfa {
    ///     delta: [(2, b'a', 0), (0, b'b', 1)].into(),
    ///     initial: [2].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// assert!(nfa.is_isomorphic_to(&renumbered)?);
    /// assert!(!nfa.is_isomorphic_to(&Nfa::from_word(b"aa"))?);
    /// # Ok::<(), NotDeterministic>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotDeterministic`] if one of the automata is not [deterministic](Automaton::is_deterministic), as there is no
    /// fast way for others.
    pub fn is_isomorphic_to(&self, other: &Automaton<K>) -> Result<bool, NotDeterministic> {
        let (&[left_root], &[right_root]) = (&*self.initial, &*other.initial) else {
            return Err(NotDeterministic);
        };

        if !self.is_deterministic() || !other.is_deterministic() {
            return Err(NotDeterministic);
        }

        let mut pairs = Pairs {
            of_left: vec![OptionalState::NONE; self.num_states()],
            of_right: vec![OptionalState::NONE; other.num_states()],
            stack: Vec::new(),
        };

        pairs.join(left_root, right_root);

        while let Some((left, right)) = pairs.stack.pop() {
            let [left_post, right_post] = [&self.delta[left], &other.delta[right]];

            if self.finals.contains(left) != other.finals.contains(right)
                || left_post.len() != right_post.len()
            {
                return Ok(false);
            }

            for ((left_key, left), (right_key, right)) in left_post.moves().zip(right_post.moves())
            {
                if left_key != right_key || !pairs.join(left, right) {
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }

    /// Removes the states that are on no accepting run and returns the new numbers of the others.
    /// [`to_trimmed`](Automaton::to_trimmed) leaves this automaton as it is.
    ///
    /// ```
    /// use mata_core::{Nfa, State};
    ///
    /// // No final state comes after state 1.
    /// let mut nfa = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'b', 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [2].into(),
    /// };
    ///
    /// let renaming = nfa.trim();
    /// assert_eq!(nfa.num_states(), 2);
    ///
    /// let [p, q, r] = [0, 1, 2].map(State::from);
    /// assert_eq!([p, q, r].map(|state| renaming.get(state)), [Some(p), None, Some(q)]);
    /// ```
    pub fn trim(&mut self) -> Renaming {
        let renaming = Renaming::keeping(&self.useful_marks(&self.initial, &self.finals));
        self.rename(&renaming);

        renaming
    }

    /// The automaton without the states that are on no accepting run. This one stays as it is, unlike with
    /// [`trim`](Automaton::trim).
    ///
    /// The result is borrowed if every state is on an accepting run, and has only the states that stay otherwise.
    ///
    /// ```
    /// use std::borrow::Cow;
    ///
    /// use mata_core::Nfa;
    ///
    /// // No final state comes after state 1.
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'b', 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [2].into(),
    /// };
    ///
    /// let trimmed = nfa.to_trimmed();
    /// assert_eq!((nfa.num_states(), trimmed.num_states()), (3, 2));
    /// assert!(matches!(trimmed.to_trimmed(), Cow::Borrowed(_)));
    /// ```
    #[must_use]
    pub fn to_trimmed(&self) -> Cow<'_, Automaton<K>> {
        let renaming = Renaming::keeping(&self.useful_marks(&self.initial, &self.finals));

        if renaming.is_identity() {
            Cow::Borrowed(self)
        } else {
            Cow::Owned(self.part(&self.initial, &self.finals, &renaming))
        }
    }

    /// The part of the automaton that lies on runs from one of `initial` to one of `finals`, and the new numbers of its
    /// states.
    ///
    /// With the initial and the final states of the automaton itself, this is a [trimmed](Automaton::trim) copy.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let (rest, _) = Nfa::from_word(b"abc").trimmed_between([1], [3]);
    /// assert!(rest.accepts(b"bc"));
    /// ```
    #[must_use]
    pub fn trimmed_between(
        &self,
        initial: impl IntoIterator<Item: Into<State>>,
        finals: impl IntoIterator<Item: Into<State>>,
    ) -> (Automaton<K>, Renaming) {
        let initial = initial.into_iter().collect::<SparseSet>();
        let finals = finals.into_iter().collect::<SparseSet>();
        let renaming = Renaming::keeping(&self.useful_marks(&initial, &finals));
        let trimmed = self.part(&initial, &finals, &renaming);

        (trimmed, renaming)
    }

    /// The states that have a new number, with their transitions and with those of `initial` and `finals` that stay.
    fn part(&self, initial: &SparseSet, finals: &SparseSet, renaming: &Renaming) -> Automaton<K> {
        let kept = self
            .states()
            .zip(self.delta.posts())
            .filter(|&(state, _)| renaming.get(state).is_some());

        let mut posts = Vec::with_capacity(renaming.num_new_states());
        posts.extend(kept.map(|(_, post)| {
            let mut post = post.clone();
            post.filter_map_targets(|target| renaming.get(target));

            post
        }));

        let rename = |states: &SparseSet| {
            let mut states = states.clone();
            states.filter_map(|state| renaming.get(state));

            states
        };

        Automaton {
            delta: Delta::from_posts(posts),
            initial: rename(initial),
            finals: rename(finals),
        }
    }

    /// The reversed automaton. It accepts the words of this one read backwards, and the states keep their numbers.
    #[doc(alias = "reverse")]
    #[must_use]
    pub fn reverted(&self) -> Automaton<K> {
        Automaton {
            delta: self.delta.reverted(self.num_states()),
            initial: self.finals.clone(),
            finals: self.initial.clone(),
        }
    }

    /// Replaces several initial states by one new state, which is also final if an initial state was. An automaton with
    /// at most one initial state stays as it is, unlike with [`add_unified_initial`](Automaton::add_unified_initial).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unify_initial(&mut self) {
        if self.initial.len() > 1 {
            self.add_unified_initial();
        }
    }

    /// Replaces several final states by one new state, which is also initial if an initial state was final. An
    /// automaton with at most one final state stays as it is, unlike with
    /// [`add_unified_final`](Automaton::add_unified_final).
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The empty word and a.
    /// let mut nfa = Nfa {
    ///     delta: [(0, b'a', 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [0, 1].into(),
    /// };
    ///
    /// nfa.unify_final();
    /// assert_eq!((nfa.initial.len(), nfa.finals.len()), (2, 1));
    ///
    /// nfa.unify_initial();
    /// assert_eq!((nfa.initial.len(), nfa.finals.len()), (1, 2));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unify_final(&mut self) {
        if self.finals.len() > 1 {
            self.add_unified_final();
        }
    }

    /// Adds a state with the transitions of all initial states, which becomes the only initial state. It is new even if
    /// there was just one initial state. [`unify_initial`](Automaton::unify_initial) keeps that one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_unified_initial(&mut self) -> State {
        let mut post = Post::new();
        let initial_posts = self.initial.iter().map(|&state| &self.delta[state]);
        K::Builder::default().extend(&mut post, initial_posts);

        let state = State::from_index(self.num_states());
        self.delta.allocate(state.index());
        self.delta.push(post);

        if self.has_accepting_start() {
            self.finals.insert(state);
        }

        self.initial.clear();
        self.initial.insert(state);

        state
    }

    /// Adds a state with transitions from all states that have one to a final state, which becomes the only final
    /// state. It is new even if there was just one final state. [`unify_final`](Automaton::unify_final) keeps that one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_unified_final(&mut self) -> State {
        let state = self.add_state();

        for post in self.delta.posts_mut() {
            for entry in post.entries_mut() {
                if entry.targets().iter().any(|&t| self.finals.contains(t)) {
                    entry.push(state);
                }
            }
        }

        if self.has_accepting_start() {
            self.initial.insert(state);
        }

        self.finals.clear();
        self.finals.insert(state);

        state
    }

    /// The automaton for the words of this one with every symbol replaced by `key`.
    #[must_use]
    pub fn one_letter_automaton<L: Key>(&self, key: L) -> Automaton<L> {
        let mut delta = Delta::with_states(self.num_states());
        let mut union = StateUnion::new();

        for (post, one_letter) in self.delta.posts().iter().zip(delta.posts_mut()) {
            let targets = union.unite(post.iter().map(Entry::targets));

            if !targets.is_empty() {
                one_letter.push(Entry::from_sorted(key, targets));
            }
        }

        self.with_delta(delta)
    }

    /// Removes the transitions that leave final states.
    ///
    /// A deterministic automaton then accepts only those of its words that have no shorter one of them as a prefix.
    pub fn stop_at_finals(&mut self) {
        let posts = self.delta.posts_mut();

        for state in &self.finals {
            if let Some(post) = posts.get_mut(state.index()) {
                *post = Post::new();
            }
        }
    }

    /// Renumbers the states and removes those without a new number.
    pub(crate) fn rename(&mut self, renaming: &Renaming) {
        if renaming.is_identity() {
            return;
        }

        self.delta.rename(|state| renaming.get(state));

        for states in [&mut self.initial, &mut self.finals] {
            states.filter_map(|state| renaming.get(state));
        }
    }

    /// The automaton with the states of this one and the transitions of `delta`.
    pub(crate) fn with_delta<L: Key>(&self, delta: Delta<L>) -> Automaton<L> {
        Automaton {
            delta,
            initial: self.initial.clone(),
            finals: self.finals.clone(),
        }
    }

    pub(crate) fn check_limits(&self, limits: &Limits) -> Result<(), LimitExceeded> {
        // It takes time to count them.
        let num_transitions = if limits.has_max_transitions() {
            self.delta.num_transitions()
        } else {
            0
        };

        limits.check_size(self.num_states(), num_transitions)
    }

    /// Checks that algorithms can number the transitions. The limits hold for results, so this automaton may exceed
    /// them.
    fn check_input(&self, limits: &Limits) -> Result<(), LimitExceeded> {
        if *limits == Limits::NONE {
            Ok(())
        } else {
            self.check_limits(&Limits::NONE.max_transitions(State::MAX_TRANSITIONS))
        }
    }

    /// Checks an automaton that is about to get so many states and transitions.
    #[inline]
    pub(crate) fn check_growth(
        &self,
        limits: &Limits,
        num_new_states: usize,
        num_new_transitions: usize,
    ) -> Result<(), LimitExceeded> {
        // It takes time to count the transitions.
        if *limits == Limits::NONE {
            return Ok(());
        }

        limits.check_size(
            self.num_states().saturating_add(num_new_states),
            self.delta
                .num_transitions()
                .saturating_add(num_new_transitions),
        )
    }
}

impl<K: Key> Default for Automaton<K> {
    fn default() -> Automaton<K> {
        Automaton::new()
    }
}

/// `&a & &b` is the automaton of [`intersection`](Automaton::intersection).
///
/// The left side of every operator may also be owned, so results can be used at once. In Rust, `-` binds tighter than
/// `&` and `&` tighter than `|`.
///
/// ```
/// use mata_core::Nfa;
///
/// let [a, b, ab] = [b"a".as_slice(), b"b", b"ab"].map(|word| Nfa::from_word(word));
/// let some = &a | &ab;
/// assert!(((&some | &b) - &a).is_equivalent_to(&(b | &ab)));
/// assert!((some & &a).is_equivalent_to(&a));
/// ```
impl<K: Key> BitAnd<&Automaton<K>> for &Automaton<K> {
    type Output = Automaton<K>;

    fn bitand(self, other: &Automaton<K>) -> Automaton<K> {
        self.intersection(other).automaton
    }
}

/// `a & &b` is the automaton of [`intersection`](Automaton::intersection).
impl<K: Key> BitAnd<&Automaton<K>> for Automaton<K> {
    type Output = Automaton<K>;

    fn bitand(self, other: &Automaton<K>) -> Automaton<K> {
        &self & other
    }
}

/// `&a | &b` is [`union`](Automaton::union).
impl<K: Key> BitOr<&Automaton<K>> for &Automaton<K> {
    type Output = Automaton<K>;

    fn bitor(self, other: &Automaton<K>) -> Automaton<K> {
        self.union(other)
    }
}

/// `a | &b` is [`union`](Automaton::union) without a copy of `a`.
impl<K: Key> BitOr<&Automaton<K>> for Automaton<K> {
    type Output = Automaton<K>;

    fn bitor(mut self, other: &Automaton<K>) -> Automaton<K> {
        self |= other;
        self
    }
}

/// `a |= &b` is [`unite`](Automaton::unite) with a copy of `b`.
impl<K: Key> BitOrAssign<&Automaton<K>> for Automaton<K> {
    fn bitor_assign(&mut self, other: &Automaton<K>) {
        self.unite(other.clone());
    }
}

/// A finite automaton over symbols, see [`Automaton`].
pub type Nfa = Automaton<Symbol>;

/// A finite automaton over intervals of symbols, which stands for the one with a transition under every symbol of each
/// interval.
///
/// Some methods are only there for an [`Nfa`], such as those for quotients. [`to_nfa`](Automaton::to_nfa) makes one,
/// which has a transition for each symbol of an interval.
///
/// The difference of `a` and `b` needs no [`Nfa`]. It is `&a & &b.complement(&a.used_symbols())`.
pub type IntervalNfa = Automaton<Interval>;

impl Nfa {
    /// The symbols of all transitions, sorted and each of them once.
    ///
    /// They are collected at the first call after a change of the transitions.
    #[must_use]
    pub fn used_symbols(&self) -> &[Symbol] {
        self.delta.used_keys()
    }

    /// The automaton with `new_symbol` applied to the symbol of every transition. This one stays as it is.
    ///
    /// Transitions that become the same are joined. The function also gets [`EPSILON`](Symbol::EPSILON), so transitions
    /// that read nothing stay so only if it returns `EPSILON` for it.
    ///
    /// Some formats and solvers want letters that are numbered from 0. The numbers are then the places of the letters
    /// in [`used_symbols`](Automaton::used_symbols), which lead back to the letters.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa::from_word(b"hello");
    /// let letters = nfa.used_symbols();
    ///
    /// let number_of: BTreeMap<_, _> = letters.iter().zip(0_u32..).collect();
    /// let numbered = nfa.map_symbols(|letter| number_of[&letter]);
    /// assert!(numbered.accepts([1_u32, 0, 2, 2, 3]));
    ///
    /// let named = numbered.map_symbols(|number| letters[number.value() as usize]);
    /// assert!(named.accepts(b"hello"));
    /// ```
    #[must_use]
    pub fn map_symbols<S: Into<Symbol>>(&self, mut new_symbol: impl FnMut(Symbol) -> S) -> Nfa {
        let transitions = self.delta.transitions().map(|transition| Transition {
            symbol: new_symbol(transition.symbol).into(),
            ..transition
        });

        let mut delta = Delta::with_states(self.delta.num_states());
        delta.extend(transitions);

        self.with_delta(delta)
    }
}

impl IntervalNfa {
    /// The symbols of all transitions.
    #[must_use]
    pub fn used_symbols(&self) -> IntervalSet {
        self.delta.used_keys().iter().copied().collect()
    }
}

/// `&a - &b` is [`difference`](Nfa::difference). It determinizes `b`, which can take exponential time.
impl Sub<&Nfa> for &Nfa {
    type Output = Nfa;

    fn sub(self, other: &Nfa) -> Nfa {
        self.difference(other)
    }
}

/// `a - &b` is [`difference`](Nfa::difference). It determinizes `b`, which can take exponential time.
impl Sub<&Nfa> for Nfa {
    type Output = Nfa;

    fn sub(self, other: &Nfa) -> Nfa {
        &self - other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_trimmed<K: Key>(automaton: &Automaton<K>) -> bool {
        let trimmed = automaton.to_trimmed();
        let mut expected = automaton.clone();
        let is_same = expected.trim().is_identity();

        trimmed.is_identical(&expected)
            && trimmed.num_states() == expected.num_states()
            && matches!(trimmed, Cow::Borrowed(_)) == is_same
    }

    #[test]
    fn trimmed_copy_of_random_automata() {
        for seed in 0..500 {
            let shape = RandomShape {
                num_states: 1 + seed as usize % 20,
                num_symbols: 3,
                num_transitions: seed as usize % 17,
                num_finals: 1 + seed as usize % 3,
            };

            let mut nfa = Nfa::random(shape, seed);
            nfa.finals.remove(0);
            nfa.initial.insert(State::from_index(shape.num_states / 2));
            assert!(is_trimmed(&nfa));
            assert!(is_trimmed(&IntervalNfa::from(&nfa)));
        }
    }
}
