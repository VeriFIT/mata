//! Union, concatenation, power, difference and quotients of languages.
//!
//! [Unions](Automaton::union) and [concatenations](Automaton::concat) append the states of one automaton to the other
//! one. A [difference](Nfa::difference) goes through pairs of sets of states, and a [quotient](Nfa::left_quotient)
//! through pairs of a state and one of the automaton for the words that are taken away. The last operation puts
//! [markers](Automaton::order_adjacent_markers) that may be swapped in one order.

use std::hash::Hash;
use std::ops::ControlFlow;
use std::{iter, mem};

use mata_types::collections::slices::SliceTable;
use mata_types::ids::OptionalState;
use rustc_hash::FxHashMap;
use thiserror::Error;

use super::search::PairStore;
use super::{Epsilon, UnknownSymbol};
use crate::delta::{Entry, Post, PostBuilder, SetLookup, StateUnion, in_order, skip_below};
use crate::{Automaton, Key, KeyGroups, LimitExceeded, Limits, Nfa, SparseSet, State, Symbol};

impl<K: Key> Automaton<K> {
    /// The automaton that accepts the words of this one and those of `other`.
    ///
    /// The states of `other` follow those of this automaton in the same order. An automaton without an initial or a
    /// final state is left out. [`unite`](Automaton::unite) does the same in place.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let union = Nfa::from_word(b"a").union(&Nfa::from_word(b"bb"));
    /// assert_eq!(union.num_states(), 2 + 3);
    /// assert!(union.accepts(b"a") && union.accepts(b"bb"));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn union(&self, other: &Automaton<K>) -> Automaton<K> {
        let mut union = self.clone();
        union.unite(other.clone());

        union
    }

    /// Makes the automaton accept the words of `other` too.
    ///
    /// The states of `other` follow those of this automaton in the same order. An automaton without an initial or a
    /// final state is left out.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unite(&mut self, other: Automaton<K>) {
        if self.initial.is_empty() || self.finals.is_empty() {
            *self = other;
            return;
        }

        if other.initial.is_empty() || other.finals.is_empty() {
            return;
        }

        let [initial, finals] = self.append_states(other);
        self.initial.extend(initial.iter().copied());
        self.finals.extend(finals.iter().copied());
    }

    /// The automaton that accepts the words that consist of a word of this one and one of `other`.
    ///
    /// Its states are those that [`append`](Automaton::append) gives, which does the same in place.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let concatenation = Nfa::from_word(b"a").concat(&Nfa::from_word(b"bb"));
    /// let expected = Nfa::from_word(b"abb");
    /// assert!(concatenation.is_equivalent_to(&expected));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn concat(&self, other: &Automaton<K>) -> Automaton<K> {
        let mut concatenation = self.clone();
        concatenation.append(other.clone());

        concatenation
    }

    /// The same as [`concat`](Automaton::concat), but with transitions under `epsilon` between the automata, as
    /// [`append_over`](Automaton::append_over) adds them.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn concat_over(&self, other: &Automaton<K>, epsilon: impl Into<Symbol>) -> Automaton<K> {
        let mut concatenation = self.clone();
        concatenation.append_over(other.clone(), epsilon);

        concatenation
    }

    /// Makes the automaton accept the words that consist of one of its words and one of `other`.
    ///
    /// The states of `other` follow those of this automaton in the same order. Every state that was final takes over
    /// the transitions of the initial states of `other`, and stays final if one of these is final.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn append(&mut self, other: Automaton<K>) {
        let accepts_empty = other.has_accepting_start();
        let [entered, finals] = self.append_states(other);

        let mut builder = K::Builder::default();
        let mut connector = Post::new();
        let entered = entered.iter().map(|&state| &self.delta[state]);
        builder.extend(&mut connector, entered);

        let connected = mem::replace(&mut self.finals, finals);
        let posts = self.delta.posts_mut();

        for &state in &connected {
            builder.extend(&mut posts[state], iter::once(&connector));
        }

        if accepts_empty {
            self.finals.extend(connected.iter().copied());
        }
    }

    /// Does the same as [`append`](Automaton::append), but connects the automata by transitions under `epsilon`.
    ///
    /// They lead from every state that was final to every initial state of `other`. The final states of the result are
    /// those of `other`.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn append_over(&mut self, other: Automaton<K>, epsilon: impl Into<Symbol>) {
        let [entered, finals] = self.append_states(other);
        let connector = Entry::from_sorted(K::from(epsilon.into()), &entered.to_sorted());

        for &state in &self.finals {
            self.delta.insert_entry(state, connector.clone());
        }

        self.finals = finals;
    }

    /// Appends the states of `other` in the same order, and returns its initial and final states with their new
    /// numbers.
    pub(crate) fn append_states(&mut self, other: Automaton<K>) -> [SparseSet; 2] {
        let offset = self.num_states();
        let num_states = offset + other.num_states();
        self.delta.append_shifted(other.delta, offset);
        // The last states can be without a post.
        self.delta.allocate(num_states);

        [other.initial, other.finals].map(|mut states| {
            states.filter_map(|state| Some(State::from_index(offset + state.index())));
            states
        })
    }

    /// The automaton that accepts the words that consist of `exponent` words of this one.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let [a, b] = [b"a", b"b"].map(|word| Nfa::from_word(word));
    /// let words = (a | &b).power(3);
    /// assert!(words.accepts(b"aba"));
    /// assert!(!words.accepts(b"ab"));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn power(self, mut exponent: u32) -> Automaton<K> {
        let mut result = Automaton::from_word(b"");
        let mut square = self;

        while exponent > 1 {
            if exponent % 2 == 1 {
                result.append(square.clone());
            }

            square.append(square.clone());
            exponent /= 2;
        }

        if exponent == 1 {
            result.append(square);
        }

        result
    }
}

/// Why two automata have no deterministic union, see [`union_det_complete`](Nfa::union_det_complete).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum UnionError {
    /// An automaton is not deterministic.
    #[error("the union requires deterministic automata")]
    NotDeterministic,
    /// A state that a run can reach has no transition under one of the symbols.
    #[error("the union requires automata that are complete over the alphabet")]
    NotComplete,
    /// The automata are over different alphabets, as one of them reads a symbol that is not one of the given ones.
    #[error("the union requires automata over the same alphabet")]
    UnknownSymbol(#[from] UnknownSymbol),
}

impl Nfa {
    /// The automaton for the words that this automaton or `other` accepts, which is again deterministic and complete.
    ///
    /// Both automata have to be deterministic and complete over `symbols`. That is, every state that a run can reach
    /// has transitions under exactly these symbols. Being complete over its own symbols is not enough, since the union
    /// would miss the words with a symbol that only the other automaton has.
    ///
    /// The states of the result are the pairs of states that the two automata reach under the same word. Transitions
    /// under epsilon read nothing, so each of them moves only one state of a pair, and the result has two of them where
    /// the automata have one.
    ///
    /// ```
    /// use mata_core::nfa::{UnionError, UnknownSymbol};
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let [only_a, only_b] = [b"a", b"b"].map(Nfa::universal);
    /// assert!(only_a.union_det_complete(&only_a, b"a").is_ok());
    ///
    /// let error = only_a.union_det_complete(&only_b, b"ab").unwrap_err();
    /// assert_eq!(error, UnionError::NotComplete);
    ///
    /// let error = only_a.union_det_complete(&only_b, b"a").unwrap_err();
    /// let symbol = Symbol::from(b'b');
    /// assert_eq!(error, UnionError::UnknownSymbol(UnknownSymbol { symbol }));
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotDeterministic`](UnionError::NotDeterministic), or for the first automaton that is not complete over
    /// `symbols`, [`UnknownSymbol`](UnionError::UnknownSymbol) if it reads another symbol and
    /// [`NotComplete`](UnionError::NotComplete) if it misses one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](crate::State::MAX_STATES) states.
    pub fn union_det_complete(
        &self,
        other: &Nfa,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<Nfa, UnionError> {
        self.union_over(other, &in_order(symbols))
    }

    /// Does the same as [`union_det_complete`](Nfa::union_det_complete) for sorted `symbols`.
    fn union_over(&self, other: &Nfa, symbols: &[Symbol]) -> Result<Nfa, UnionError> {
        if !self.is_deterministic() || !other.is_deterministic() {
            return Err(UnionError::NotDeterministic);
        }

        if !self.is_complete_over(symbols)? || !other.is_complete_over(symbols)? {
            return Err(UnionError::NotComplete);
        }

        // Every word leads to a pair, since neither automaton gets stuck.
        let union = self.product(other, |left, right| {
            self.finals.contains(left) || other.finals.contains(right)
        });

        Ok(union.automaton)
    }
}

/// A new state of a difference that is being built, see [`difference_while`](Nfa::difference_while).
#[derive(Clone, Copy, Debug)]
pub struct DiscoveredState<'a> {
    /// The states that the first automaton can be in after a word that leads to the new state, sorted. Those that it
    /// reaches only by transitions that read nothing are left out.
    pub included: &'a [State],
    /// The states that the second automaton can be in after the same word, sorted and with the same ones left out. If
    /// there are none, the second automaton rejects every longer word, too.
    pub excluded: &'a [State],
    /// The new state.
    pub state: State,
    /// The difference so far, with the new state and the transition that leads to it.
    pub difference: &'a Nfa,
}

/// The difference while it is built. `P` stands for a pair of sets of states.
struct DifferenceBuilder<'a, P, F> {
    included: &'a Nfa,
    excluded: &'a Nfa,
    difference: &'a mut Nfa,
    discover: F,
    /// The state of the difference for each pair.
    states: FxHashMap<P, State>,
    /// The states whose transitions are missing, with their pairs.
    stack: Vec<(State, P)>,
}

impl<'a, P, F> DifferenceBuilder<'a, P, F>
where
    P: Copy + Eq + Hash,
    F: FnMut(DiscoveredState<'_>) -> ControlFlow<()>,
{
    fn new(
        included: &'a Nfa,
        excluded: &'a Nfa,
        difference: &'a mut Nfa,
        discover: F,
    ) -> DifferenceBuilder<'a, P, F> {
        DifferenceBuilder {
            included,
            excluded,
            difference,
            discover,
            states: FxHashMap::default(),
            stack: Vec::new(),
        }
    }

    /// Builds the difference until `discover` breaks, from the initial pair on, which has the two sets `initial`.
    ///
    /// `expand` adds the transitions of a state with the given pair.
    fn run(
        mut self,
        pair: P,
        initial: [&[State]; 2],
        mut expand: impl FnMut(&mut Self, State, P) -> ControlFlow<()>,
    ) {
        self.difference.delta.allocate(1);
        self.difference.initial.insert(State::default());
        let mut flow = self.add_state(pair, initial);

        while flow.is_continue()
            && let Some((state, pair)) = self.stack.pop()
        {
            flow = expand(&mut self, state, pair);
        }
    }

    /// Adds a transition to the state of `pair`, which has the two `sets`.
    #[inline]
    fn connect(
        &mut self,
        source: State,
        symbol: Symbol,
        pair: P,
        sets: [&[State]; 2],
    ) -> ControlFlow<()> {
        if let Some(&state) = self.states.get(&pair) {
            self.difference.delta.insert(source, symbol, state);
            ControlFlow::Continue(())
        } else {
            let state = State::from_index(self.states.len());
            self.difference.delta.insert(source, symbol, state);

            self.add_state(pair, sets)
        }
    }

    /// Adds the next state, which stands for `pair`, and reports it.
    fn add_state(&mut self, pair: P, [included, excluded]: [&[State]; 2]) -> ControlFlow<()> {
        let state = State::from_index(self.states.len());
        self.states.insert(pair, state);
        self.stack.push((state, pair));

        if self.included.is_accepting(included) && !self.excluded.is_accepting(excluded) {
            self.difference.finals.insert(state);
        }

        (self.discover)(DiscoveredState {
            included,
            excluded,
            state,
            difference: self.difference,
        })
    }
}

/// The difference of two deterministic automata. Every set has one state, or none for the sink of the complement.
impl<F> DifferenceBuilder<'_, (State, OptionalState), F>
where
    F: FnMut(DiscoveredState<'_>) -> ControlFlow<()>,
{
    fn run_on_states(self, included: State, excluded: State) {
        let pair = (included, excluded.into());

        self.run(pair, [&[included], &[excluded]], |builder, source, pair| {
            let (included, excluded) = pair;
            let mut rest = excluded
                .get()
                .map_or(&[][..], |state| &builder.excluded.delta[state]);

            for entry in &builder.included.delta[included] {
                let symbol = entry.key();
                rest = skip_below(rest, symbol);

                let included = entry.targets();
                let excluded = rest.first().filter(|other| other.key() == symbol);
                let excluded = excluded.map_or(&[][..], Entry::targets);
                let pair = (included[0], excluded.first().copied().into());
                builder.connect(source, symbol, pair, [included, excluded])?;
            }

            ControlFlow::Continue(())
        });
    }
}

/// The difference of any two automata. A pair has the numbers of its sets.
impl<F> DifferenceBuilder<'_, (usize, usize), F>
where
    F: FnMut(DiscoveredState<'_>) -> ControlFlow<()>,
{
    fn run_on_sets(self) {
        let mut included_sets = SliceTable::new();
        let mut excluded_sets = SliceTable::new();
        let mut groups = KeyGroups::new();
        let mut lookup = SetLookup::new(&self.excluded.delta);
        let mut union = StateUnion::new();

        let included = self.included.initial.to_sorted();
        let excluded = self.excluded.initial.to_sorted();
        let (first_included, _) = included_sets.find_or_insert(&included);
        let (first_excluded, _) = excluded_sets.find_or_insert(&excluded);
        let pair = (first_included, first_excluded);

        self.run(pair, [&included, &excluded], |builder, source, pair| {
            let included = included_sets.get(pair.0);
            groups.start(included.iter().map(|&state| &builder.included.delta[state]));
            lookup.start(excluded_sets.get(pair.1));

            while let Some((symbol, entries)) = groups.next_group() {
                let included = union.unite(entries.iter().map(|entry| entry.targets()));
                let (included, _) = included_sets.find_or_insert(included);

                let entries = lookup.entries(symbol).iter();
                let excluded = union.unite(entries.map(|entry| entry.targets()));
                let (excluded, _) = excluded_sets.find_or_insert(excluded);

                let sets = [included_sets.get(included), excluded_sets.get(excluded)];
                builder.connect(source, symbol, (included, excluded), sets)?;
            }

            ControlFlow::Continue(())
        });
    }
}

impl Nfa {
    /// A deterministic automaton for the words that this automaton accepts and `other` rejects.
    ///
    /// Its states stand for the pairs of sets of states that the two automata can be in after the same word.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let [a, b] = [b"a", b"b"].map(|word| Nfa::from_word(word));
    /// let a_or_b = &a | &b;
    /// assert!(a_or_b.difference(&a).is_equivalent_to(&b));
    /// assert!(a.difference(&a_or_b).is_lang_empty());
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn difference(&self, other: &Nfa) -> Nfa {
        self.difference_with(other, Epsilon::default())
    }

    /// Does the same as [`difference`](Nfa::difference), where `epsilon` says which transitions read nothing.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn difference_with(&self, other: &Nfa, epsilon: Epsilon) -> Nfa {
        self.difference_while(other, epsilon, |_| ControlFlow::Continue(()))
    }

    /// Does the same as [`difference`](Nfa::difference), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn difference_within(&self, other: &Nfa, limits: &Limits) -> Result<Nfa, LimitExceeded> {
        let epsilon = Epsilon::default();
        let difference = self.difference_while(other, epsilon, |new| limits.after(new.state));
        difference.check_limits(limits)?;

        Ok(difference)
    }

    /// Builds the [`difference`](Nfa::difference) until `discover` breaks, and returns the part that was built.
    ///
    /// `discover` is called for every new state. The first one is the initial state, and every other one comes right
    /// after the first transition to it.
    ///
    /// ```
    /// use std::ops::ControlFlow;
    ///
    /// use mata_core::Nfa;
    /// use mata_core::nfa::Epsilon;
    ///
    /// // The difference has one state for each number of symbols read so far.
    /// let [short, long] = ["aaa", "aaaaaaaaa"].map(|word| Nfa::from_word(word.chars()));
    /// let part = long.difference_while(&short, Epsilon::default(), |new| {
    ///     if new.excluded.is_empty() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    /// });
    /// assert_eq!(part.num_states(), 5);
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn difference_while(
        &self,
        other: &Nfa,
        epsilon: Epsilon,
        discover: impl FnMut(DiscoveredState<'_>) -> ControlFlow<()>,
    ) -> Nfa {
        let [included, excluded] = [self, other].map(|nfa| nfa.without_epsilon(epsilon));
        let mut difference = Nfa::new();
        included.difference_into(&mut difference, &excluded, discover);

        difference
    }

    /// Does the same as [`difference_while`](Nfa::difference_while), but builds the difference in the place of
    /// `difference`, where `discover` sees it. [`EPSILON`](Symbol::EPSILON) is a symbol like the others.
    #[doc(hidden)]
    pub fn difference_into(
        &self,
        difference: &mut Nfa,
        other: &Nfa,
        discover: impl FnMut(DiscoveredState<'_>) -> ControlFlow<()>,
    ) {
        *difference = Nfa::new();

        if let (Some(included), Some(excluded)) = (only_initial(self), only_initial(other)) {
            DifferenceBuilder::new(self, other, difference, discover)
                .run_on_states(included, excluded);
        } else {
            DifferenceBuilder::new(self, other, difference, discover).run_on_sets();
        }
    }
}

/// The initial state of a deterministic automaton, nothing for other automata.
fn only_initial(nfa: &Nfa) -> Option<State> {
    match *nfa.initial {
        [state] if nfa.delta.has_unique_targets() => Some(state),
        _ => None,
    }
}

/// The words that are read.
struct WordSet<'a> {
    nfa: &'a Nfa,
    /// The states on an accepting run. The others lead to no word.
    is_useful: Vec<bool>,
    /// The first symbol that reads nothing.
    first_epsilon: Option<Symbol>,
}

impl<'a> WordSet<'a> {
    fn new(nfa: &'a Nfa, epsilon: Epsilon) -> WordSet<'a> {
        WordSet {
            nfa,
            is_useful: nfa.useful_marks(&nfa.initial, &nfa.finals),
            first_epsilon: epsilon.first(),
        }
    }

    /// Whether `symbol` reads a symbol of a word.
    #[inline]
    fn is_letter(&self, symbol: Symbol) -> bool {
        self.first_epsilon.is_none_or(|first| symbol < first)
    }

    fn useful<'b>(&'b self, states: &'b [State]) -> impl Iterator<Item = State> + 'b {
        states
            .iter()
            .copied()
            .filter(|state| self.is_useful[*state])
    }

    /// The entries of `post` that read nothing.
    fn epsilon_entries<'b>(&self, post: &'b Post) -> &'b [Entry] {
        &post[post.partition_point(|entry| self.is_letter(entry.key()))..]
    }
}

impl Nfa {
    /// The automaton that accepts what is left of the words of this one without a word of `prefixes` at the front.
    ///
    /// It accepts `w` if this automaton accepts `u w` for some `u` that `prefixes` accepts. Its initial states are
    /// those that this automaton reaches by such a `u`, and nothing else differs, so it may have states that no run
    /// reaches.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let quotient = Nfa::from_word(b"abc").left_quotient(&Nfa::from_word(b"ab"));
    /// assert_eq!(quotient.initial, [2].into());
    /// ```
    #[must_use]
    pub fn left_quotient(&self, prefixes: &Nfa) -> Nfa {
        self.left_quotient_with(prefixes, Epsilon::default())
    }

    /// Does the same as [`left_quotient`](Nfa::left_quotient), where `epsilon` says which transitions of both automata
    /// read nothing.
    #[must_use]
    pub fn left_quotient_with(&self, prefixes: &Nfa, epsilon: Epsilon) -> Nfa {
        self.clone().into_left_quotient(prefixes, epsilon)
    }

    /// The result of [`left_quotient_with`](Nfa::left_quotient_with) in the memory of this automaton.
    #[must_use]
    pub fn into_left_quotient(mut self, prefixes: &Nfa, epsilon: Epsilon) -> Nfa {
        let words = WordSet::new(prefixes, epsilon);

        self.initial = reached_by_words(
            self.num_states(),
            &self.initial,
            &words,
            |state, word_states, found| found.follow(&self.delta[state], word_states, &words),
        );

        self
    }

    /// The automaton that accepts what is left of the words of this one without a word of `suffixes` at the end.
    ///
    /// It accepts `u` if this automaton accepts `u w` for some `w` that `suffixes` accepts. Its final states are those
    /// from which this automaton accepts such a `w`, and nothing else differs, so it may have states that reach no
    /// final one.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let quotient = Nfa::from_word(b"abc").right_quotient(&Nfa::from_word(b"bc"));
    /// assert!(quotient.is_equivalent_to(&Nfa::from_word(b"a")));
    /// ```
    #[must_use]
    pub fn right_quotient(&self, suffixes: &Nfa) -> Nfa {
        self.right_quotient_with(suffixes, Epsilon::default())
    }

    /// Does the same as [`right_quotient`](Nfa::right_quotient), where `epsilon` says which transitions of both
    /// automata read nothing.
    #[must_use]
    pub fn right_quotient_with(&self, suffixes: &Nfa, epsilon: Epsilon) -> Nfa {
        self.clone().into_right_quotient(suffixes, epsilon)
    }

    /// The result of [`right_quotient_with`](Nfa::right_quotient_with) in the memory of this automaton.
    #[must_use]
    pub fn into_right_quotient(mut self, suffixes: &Nfa, epsilon: Epsilon) -> Nfa {
        let reverted = suffixes.reverted();
        let words = WordSet::new(&reverted, epsilon);

        // Turning the automaton around would take longer than the search on large automata, since every pair of a state
        // and a symbol would need a set of targets of its own.
        let mut incoming = self.delta.incoming(self.num_states());

        for state in self.states() {
            incoming
                .get_mut(state.index())
                .sort_by_key(|&(symbol, _)| symbol);
        }

        self.finals = reached_by_words(
            self.num_states(),
            &self.finals,
            &words,
            |state, word_states, found| {
                found.follow_back(incoming.get(state.index()), word_states, &words);
            },
        );

        self
    }
}

/// What the search has found so far.
struct QuotientSearch<'a> {
    /// The pairs of a state of the automaton and one of the words.
    pairs: PairStore,
    word_ends: &'a SparseSet,
    /// The states of the automaton in a pair with the end of a word.
    states: SparseSet,
}

impl QuotientSearch<'_> {
    #[inline]
    fn visit(&mut self, state: State, word_state: State) {
        if self.pairs.insert(state, word_state) && self.word_ends.contains(word_state) {
            self.states.insert(state);
        }
    }

    /// Visits the pairs after those of `word_states` with a state that has the transitions in `post`.
    fn follow(&mut self, post: &Post, word_states: &[State], words: &WordSet<'_>) {
        for entry in words.epsilon_entries(post) {
            for &target in entry.targets() {
                for &word_state in word_states {
                    self.visit(target, word_state);
                }
            }
        }

        for &word_state in word_states {
            let common = words.nfa.delta[word_state]
                .common(post)
                .take_while(|(entry, _)| words.is_letter(entry.key()));

            for (word_entry, entry) in common {
                for word_target in words.useful(word_entry.targets()) {
                    for &target in entry.targets() {
                        self.visit(target, word_target);
                    }
                }
            }
        }
    }

    /// Does the same against the transitions, for a state with the `incoming` ones. They are given by their symbol, in
    /// ascending order, and their source.
    fn follow_back(
        &mut self,
        incoming: &[(Symbol, State)],
        word_states: &[State],
        words: &WordSet<'_>,
    ) {
        for &word_state in word_states {
            let mut word_entries = words.nfa.delta[word_state].iter().peekable();

            for &(symbol, source) in incoming {
                if !words.is_letter(symbol) {
                    self.visit(source, word_state);
                    continue;
                }

                while word_entries.next_if(|entry| entry.key() < symbol).is_some() {}

                if let Some(entry) = word_entries.peek()
                    && entry.key() == symbol
                {
                    for word_target in words.useful(entry.targets()) {
                        self.visit(source, word_target);
                    }
                }
            }
        }
    }
}

/// The states that are reached from one of `starts` while a whole word of `words` is read.
///
/// `expand` visits the pairs after those of a state with some states of `words`, but not those after a move of `words`
/// alone.
fn reached_by_words(
    num_states: usize,
    starts: &SparseSet,
    words: &WordSet<'_>,
    expand: impl Fn(State, &[State], &mut QuotientSearch<'_>),
) -> SparseSet {
    let mut found = QuotientSearch {
        pairs: PairStore::new(num_states, words.nfa.num_states()),
        word_ends: &words.nfa.finals,
        states: SparseSet::new(),
    };

    for word_state in words.useful(&words.nfa.initial) {
        for &state in starts {
            found.visit(state, word_state);
        }
    }

    let mut word_states = Vec::new();

    while let Some(state) = found.pairs.take_batch(&mut word_states) {
        for &word_state in &word_states {
            for entry in words.epsilon_entries(&words.nfa.delta[word_state]) {
                for word_target in words.useful(entry.targets()) {
                    found.visit(state, word_target);
                }
            }
        }

        expand(state, &word_states, &mut found);
    }

    found.states
}

/// The states of the result, each of which is a state of `automaton` after a marker.
struct MarkerCopies<'a, K: Key> {
    automaton: &'a Automaton<K>,
    num_markers: usize,
    /// For every state the copy outside a block of markers and the one after each marker.
    numbers: Vec<OptionalState>,
    /// The copies that have no transitions yet, with the rank of the last marker.
    stack: Vec<(State, Option<usize>)>,
    result: Automaton<K>,
}

impl<'a, K: Key> MarkerCopies<'a, K> {
    fn new(automaton: &'a Automaton<K>, num_markers: usize) -> MarkerCopies<'a, K> {
        MarkerCopies {
            automaton,
            num_markers,
            numbers: vec![OptionalState::NONE; automaton.num_states() * (num_markers + 1)],
            stack: Vec::new(),
            result: Automaton::new(),
        }
    }

    /// The copy of `state` after the marker with rank `last_rank`.
    #[inline]
    fn of(&mut self, state: State, last_rank: Option<usize>) -> State {
        let index = state.index() * (self.num_markers + 1) + last_rank.map_or(0, |rank| rank + 1);

        self.numbers[index]
            .get()
            .unwrap_or_else(|| self.add(state, last_rank, index))
    }

    /// Adds a copy, whose number goes to `index`.
    #[cold]
    fn add(&mut self, state: State, last_rank: Option<usize>, index: usize) -> State {
        let copy = self.result.add_state();
        self.numbers[index] = copy.into();
        self.stack.push((state, last_rank));

        if self.automaton.finals.contains(state) {
            self.result.finals.insert(copy);
        }

        copy
    }
}

impl<K: Key> Automaton<K> {
    /// The automaton that accepts the words of this one in which neighbouring markers are in the order of `markers`.
    ///
    /// A marker is a symbol whose order among its neighbours has no meaning, such as the ends of two groups at the same
    /// place. If the language has all orders of neighbouring markers, one word is left for all that differ only by the
    /// order. A marker may repeat.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let both = Nfa::from_word(b"xmn") | &Nfa::from_word(b"xnm");
    /// let ordered = both.order_adjacent_markers(b"mn");
    /// assert!(ordered.accepts(b"xmn"));
    /// assert!(!ordered.accepts(b"xnm"));
    /// ```
    ///
    /// The result has no useless states. It has several copies of a state only if this may have to refuse a marker.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn order_adjacent_markers(
        &self,
        markers: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Automaton<K> {
        self.order_markers(markers.into_iter().map(Into::into).collect())
    }

    fn order_markers(&self, markers: Vec<Symbol>) -> Automaton<K> {
        let num_ranks = markers.len();
        let mut markers = markers.into_iter().zip(0..).collect::<Vec<_>>();
        markers.sort_unstable();
        markers.dedup_by_key(|&mut (marker, _)| marker);

        let lowest_ranks = self
            .states()
            .map(|state| {
                self.delta[state]
                    .iter()
                    .flat_map(|entry| markers_in(entry.key(), &markers))
                    .map(|&(_, rank)| rank)
                    .min()
            })
            .collect::<Vec<_>>();

        let mut copies = MarkerCopies::new(self, num_ranks);

        for &state in &self.initial {
            let copy = copies.of(state, None);
            copies.result.initial.insert(copy);
        }

        let mut targets = Vec::new();
        let mut post = Post::new();

        while let Some((state, last_rank)) = copies.stack.pop() {
            let source = copies.of(state, last_rank);

            for entry in &self.delta[state] {
                for (key, rank) in parts_between_markers(entry.key(), &markers) {
                    if rank.is_some() && rank < last_rank {
                        continue;
                    }

                    targets.clear();

                    for &target in entry.targets() {
                        let is_refusing =
                            lowest_ranks[target].is_some_and(|lowest| Some(lowest) < rank);
                        targets.push(copies.of(target, rank.filter(|_| is_refusing)));
                    }

                    // Two targets have two copies, but maybe in another order.
                    targets.sort_unstable();

                    if !targets.is_empty() {
                        post.push(Entry::from_sorted(key, &targets));
                    }
                }
            }

            copies.result.delta.post_mut(source).append_all(&mut post);
        }

        copies.result.trim();

        copies.result
    }
}

/// The markers in `key` with their ranks and the parts between them, from the first symbol to the last one.
fn parts_between_markers<K: Key>(
    key: K,
    markers: &[(Symbol, usize)],
) -> impl Iterator<Item = (K, Option<usize>)> {
    let mut markers = markers_in(key, markers);
    let mut rest = Some(key);

    iter::from_fn(move || {
        let key = rest.take()?;

        let Some((&(marker, rank), others)) = markers.split_first() else {
            return Some((key, None));
        };

        if key.first_symbol() < marker {
            rest = Some(key.part_from(marker));
            return Some((key.part_below(marker), None));
        }

        markers = others;

        if marker == key.last_symbol() {
            return Some((key, Some(rank)));
        }

        let next = Symbol::new(marker.value() + 1);
        rest = Some(key.part_from(next));

        Some((key.part_below(next), Some(rank)))
    })
}

/// The items of the sorted `markers` that are in `key`.
fn markers_in<K: Key>(key: K, markers: &[(Symbol, usize)]) -> &[(Symbol, usize)] {
    let start = markers.partition_point(|&(marker, _)| marker < key.first_symbol());
    let num_inside = markers[start..].partition_point(|&(marker, _)| marker <= key.last_symbol());

    &markers[start..start + num_inside]
}
