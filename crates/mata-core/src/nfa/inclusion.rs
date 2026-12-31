//! Inclusion, equivalence and universality of languages.
//!
//! A search goes through what the two automata can be in after the same word and looks for a word that only the first
//! one accepts. [`AntichainSearch`] has pairs of a state of the first automaton and a set of states of the second one.
//! It skips a pair if it has seen the same state with a subset of the set. [`CongruenceSearch`] has pairs of two sets
//! and skips a pair that follows from the others by congruence. Universality has searches of its own over sets of
//! states.

use std::borrow::Cow;
use std::ops::ControlFlow;

use indexmap::IndexMap;
use mata_types::ids::Distance;
use rustc_hash::FxBuildHasher;

use super::search::{
    Antichain, Macrostate, SearchNode, SetNode, Step, run_to, steps_back, word_to,
};
use super::{Distances, Epsilon};
use crate::delta::{SuccessorLookup, SuccessorWalk, in_order};
use crate::{Automaton, IntervalNfa, IntervalSet, Key, Nfa, Run, State, Symbol, Word};

/// An algorithm for the inclusion of languages.
///
/// Both look for a word that only the first automaton accepts. They go through the sets of states that the second one
/// can be in after a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InclusionAlgorithm {
    /// Pairs each of these sets with one state of the first automaton, and keeps only the pairs whose sets are not
    /// supersets of other ones. This is the default.
    ///
    /// M. De Wulf, L. Doyen, T. A. Henzinger and J.-F. Raskin, "Antichains: A new algorithm for checking universality
    /// of finite automata", CAV 2006.
    #[default]
    Antichains,
    /// Pairs each of these sets with a set of states of the first automaton, and skips the pairs that follow from the
    /// others by congruence (HKC).
    ///
    /// F. Bonchi and D. Pous, "Checking NFA equivalence with bisimulations up to congruence", POPL 2013.
    Congruence,
}

/// How the languages of two automata are compared.
///
/// ```
/// use mata_core::nfa::{Epsilon, InclusionOptions};
/// use mata_core::{Nfa, Symbol};
///
/// let word = Nfa::from_word([Symbol::EPSILON]);
/// let empty_word = Nfa::from_word(b"");
/// assert!(word.is_equivalent_to(&empty_word));
///
/// let options = InclusionOptions {
///     epsilon: Epsilon::Symbol,
///     ..InclusionOptions::default()
/// };
/// assert!(!word.is_equivalent_to_with(&empty_word, options));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InclusionOptions {
    /// The algorithm.
    pub algorithm: InclusionAlgorithm,
    /// Which transitions read nothing.
    pub epsilon: Epsilon,
}

/// A word that only one of two automata accepts, see [`find_distinguishing_word`](Automaton::find_distinguishing_word),
/// or an accepting run over it, see [`find_distinguishing_run`](Automaton::find_distinguishing_run).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Distinction<T> {
    /// The first automaton accepts it, and the second one rejects the word.
    OnlyFirst(T),
    /// The second automaton accepts it, and the first one rejects the word.
    OnlySecond(T),
}

impl<T> Distinction<T> {
    /// The word or the run, whichever automaton accepts it.
    ///
    /// ```
    /// use mata_core::nfa::Distinction;
    /// use mata_core::{Nfa, Symbol, Word};
    ///
    /// let only_ab = Nfa::from_word(b"ab");
    /// let distinction = Nfa::new().find_distinguishing_word(&only_ab);
    ///
    /// let word = Word::from(b"ab".map(Symbol::from));
    /// assert_eq!(distinction, Some(Distinction::OnlySecond(word.clone())));
    /// assert_eq!(distinction.map(Distinction::into_inner), Some(word));
    /// ```
    #[must_use]
    pub fn into_inner(self) -> T {
        match self {
            Distinction::OnlyFirst(inner) | Distinction::OnlySecond(inner) => inner,
        }
    }
}

/// An automaton to compare with another one, without transitions that read nothing.
struct NfaOperand<'a, K: Key> {
    automaton: Cow<'a, Automaton<K>>,
    /// The distances of the states to a final state.
    distances: Distances,
}

impl<'a, K: Key> NfaOperand<'a, K> {
    fn new(automaton: &'a Automaton<K>, epsilon: Epsilon) -> NfaOperand<'a, K> {
        let automaton = automaton.without_epsilon(epsilon);
        let distances = automaton.distances_to_final();

        NfaOperand {
            automaton,
            distances,
        }
    }

    /// An accepting run over a word that the other automaton rejects, or nothing if there is no such word.
    fn find_run_not_in(&self, other: &NfaOperand<K>, algorithm: InclusionAlgorithm) -> Option<Run> {
        let run = match algorithm {
            InclusionAlgorithm::Antichains => AntichainSearch::new(self, other).find_run(),
            InclusionAlgorithm::Congruence => CongruenceSearch::new(self, other).find_run(),
        }?;

        let run = self.automaton.complete_run(run, self.distances.as_slice());

        Some(run.expect("the search ends in a state that reaches a final one"))
    }

    /// Those of `states` from which a run reaches a final state, and the length of a shortest word accepted from one of
    /// them.
    ///
    /// The other states do not matter for the words that a set of states accepts, and without them more sets are
    /// comparable. If there are any, the result is in `buffer`.
    #[inline]
    fn useful_among<'b>(
        &self,
        states: &'b [State],
        buffer: &'b mut Vec<State>,
    ) -> (&'b [State], Distance) {
        let distance = |state: State| self.distances.as_slice()[state];
        let mut least = Distance::NO_PATH;
        let mut all_useful = true;

        for &state in states {
            least = least.min(distance(state));
            all_useful &= distance(state) != Distance::NO_PATH;
        }

        if all_useful {
            return (states, least);
        }

        buffer.clear();
        buffer.extend(
            states
                .iter()
                .filter(|&&state| distance(state) != Distance::NO_PATH),
        );

        (buffer, least)
    }
}

/// A state of the smaller automaton after some word. The set of a node has the states that the bigger one is in then.
struct StateNode {
    step: Step,
    state: State,
}

/// Inclusion by pairs of a state of the smaller automaton and the set of states of the bigger one after the same word.
struct AntichainSearch<'a, K: Key> {
    smaller: &'a NfaOperand<'a, K>,
    bigger: &'a NfaOperand<'a, K>,
    nodes: Vec<SetNode<StateNode>>,
    /// The nodes to be processed.
    stack: Vec<usize>,
    /// The nodes that have a set, for each state of the smaller automaton.
    antichains: Vec<Antichain>,
}

impl<'a, K: Key> AntichainSearch<'a, K> {
    fn new(
        smaller: &'a NfaOperand<'a, K>,
        bigger: &'a NfaOperand<'a, K>,
    ) -> AntichainSearch<'a, K> {
        AntichainSearch {
            smaller,
            bigger,
            nodes: Vec::new(),
            stack: Vec::new(),
            antichains: vec![Antichain::default(); smaller.automaton.num_states()],
        }
    }

    /// The start of an accepting run of the smaller automaton. A shortest rest of it gives a word that the bigger one
    /// rejects.
    fn find_run(mut self) -> Option<Run> {
        let last = self.run().break_value()?;

        Some(run_to(
            last,
            |node| self.nodes[node].data.step,
            |node| self.nodes[node].data.state,
        ))
    }

    /// Breaks at a node whose state accepts a word that is too short for its set.
    fn run(&mut self) -> ControlFlow<usize> {
        let mut buffer = Vec::new();
        let initial = self.bigger.automaton.initial.to_sorted();
        let (states, distance) = self.bigger.useful_among(&initial, &mut buffer);
        let macrostate = Macrostate::new(states);

        for &state in &self.smaller.automaton.initial {
            let step = Step::root(self.nodes.len());
            self.visit(state, macrostate, distance, step)?;
        }

        let mut lookup = K::Lookup::new(&self.bigger.automaton.delta);

        while let Some(parent) = self.stack.pop() {
            let node = &self.nodes[parent];

            let Some(states) = node.set() else {
                continue;
            };

            lookup.start(states);

            for entry in &self.smaller.automaton.delta[node.data.state] {
                let mut rest = Some(entry.key());

                while let Some(key) = rest {
                    let (part, successors) = lookup.first_part(key);
                    rest = key.rest_after(part);
                    let symbol = part.first_symbol();
                    let (states, distance) = self.bigger.useful_among(successors, &mut buffer);
                    let macrostate = Macrostate::new(states);

                    for &target in entry.targets() {
                        self.visit(target, macrostate, distance, Step { parent, symbol })?;
                    }
                }
            }
        }

        ControlFlow::Continue(())
    }

    /// Adds a node unless its state is useless or its pair follows from others. `distance` is that of the set.
    #[inline]
    fn visit(
        &mut self,
        state: State,
        macrostate: Macrostate,
        distance: Distance,
        step: Step,
    ) -> ControlFlow<usize> {
        let state_distance = self.smaller.distances.as_slice()[state];

        if state_distance == Distance::NO_PATH
            || self.antichains[state].covers(&self.nodes, macrostate)
        {
            return ControlFlow::Continue(());
        }

        let node = self.add_node(state, macrostate, step);

        if state_distance < distance {
            ControlFlow::Break(node)
        } else {
            ControlFlow::Continue(())
        }
    }

    // The checks before it are what most of the time goes into, and they stay small enough for the loop around them.
    #[inline(never)]
    fn add_node(&mut self, state: State, macrostate: Macrostate, step: Step) -> usize {
        let node = self.nodes.len();
        self.nodes
            .push(SetNode::new(macrostate, StateNode { step, state }));

        self.antichains[state].insert(&mut self.nodes, macrostate, node);
        self.stack.push(node);

        node
    }
}

/// The states that the two automata are in after the same word.
struct PairNode {
    step: Step,
    smaller: Box<[State]>,
    bigger: Box<[State]>,
    /// The number of antichains that still have this node. Without any, the pair follows from others.
    num_antichains: usize,
}

impl SearchNode for PairNode {
    fn states(&self) -> &[State] {
        &self.bigger
    }

    fn leave_antichain(&mut self) {
        self.num_antichains -= 1;
    }
}

/// Inclusion by bisimulation up to congruence.
///
/// A search goes through the pairs of sets of states `X` of the smaller and `Y` of the bigger automaton that a word
/// leads to, and checks that `X` together with `Y` accepts the same words as `Y`. A pair need not be processed if it
/// follows by congruence from the other ones. For pairs of this shape, that is so if every state of `X` is in the
/// first set of a pair whose second set is a subset of `Y`. An antichain for each state of the smaller automaton
/// answers this, so no set has to be rewritten.
struct CongruenceSearch<'a, K: Key> {
    smaller: &'a NfaOperand<'a, K>,
    bigger: &'a NfaOperand<'a, K>,
    nodes: Vec<PairNode>,
    /// The nodes to be processed.
    stack: Vec<usize>,
    /// For each state of the smaller automaton, nodes that have it in their first set, compared by the second one.
    antichains: Vec<Antichain>,
    /// Room for the useful states of the next pair.
    buffers: [Vec<State>; 2],
    /// The states of the smaller automaton whose antichains get the next node.
    uncovered: Vec<State>,
}

impl<'a, K: Key> CongruenceSearch<'a, K> {
    fn new(
        smaller: &'a NfaOperand<'a, K>,
        bigger: &'a NfaOperand<'a, K>,
    ) -> CongruenceSearch<'a, K> {
        CongruenceSearch {
            smaller,
            bigger,
            nodes: Vec::new(),
            stack: Vec::new(),
            antichains: vec![Antichain::default(); smaller.automaton.num_states()],
            buffers: [Vec::new(), Vec::new()],
            uncovered: Vec::new(),
        }
    }

    /// The start of an accepting run of the smaller automaton. A shortest rest of it gives a word that the bigger one
    /// rejects.
    fn find_run(mut self) -> Option<Run> {
        let last = self.run().break_value()?;
        let distances = self.smaller.distances.as_slice();
        let delta = &self.smaller.automaton.delta;

        let mut state = *self.nodes[last]
            .smaller
            .iter()
            .min_by_key(|state| distances[**state])
            .expect("a set that accepts a word is not empty");

        let mut run = Run::default();
        run.path.push(state);

        for step in steps_back(last, |node| self.nodes[node].step) {
            state = *self.nodes[step.parent]
                .smaller
                .iter()
                .find(|&&source| delta.contains(source, step.symbol, state))
                .expect("each state of a set is reached from the set before");

            run.word.push(step.symbol);
            run.path.push(state);
        }

        run.word.reverse();
        run.path.reverse();

        Some(run)
    }

    /// Breaks at a node whose first set accepts a word that is too short for the second one.
    fn run(&mut self) -> ControlFlow<usize> {
        let [smaller_initial, bigger_initial] =
            [self.smaller, self.bigger].map(|side| side.automaton.initial.to_sorted());

        self.visit(&smaller_initial, &bigger_initial, Step::root(0))?;

        let mut walk = K::Walk::new(&self.smaller.automaton.delta, None);
        let mut lookup = K::Lookup::new(&self.bigger.automaton.delta);

        while let Some(parent) = self.stack.pop() {
            let node = &self.nodes[parent];

            if node.num_antichains == 0 {
                continue;
            }

            walk.start(&node.smaller);
            lookup.start(&node.bigger);

            while let Some((key, smaller_states)) = walk.next_key() {
                if smaller_states.is_empty() {
                    continue;
                }

                let mut rest = Some(key);

                while let Some(key) = rest {
                    let (part, bigger_states) = lookup.first_part(key);
                    rest = key.rest_after(part);
                    let symbol = part.first_symbol();
                    self.visit(smaller_states, bigger_states, Step { parent, symbol })?;
                }
            }
        }

        ControlFlow::Continue(())
    }

    /// Adds a node with the useful states of a pair, unless the pair follows from others.
    fn visit(
        &mut self,
        smaller_states: &[State],
        bigger_states: &[State],
        step: Step,
    ) -> ControlFlow<usize> {
        let [smaller_buffer, bigger_buffer] = &mut self.buffers;
        let (smaller_states, smaller_distance) =
            self.smaller.useful_among(smaller_states, smaller_buffer);

        if smaller_states.is_empty() {
            return ControlFlow::Continue(());
        }

        let (bigger_states, bigger_distance) =
            self.bigger.useful_among(bigger_states, bigger_buffer);
        let macrostate = Macrostate::new(bigger_states);

        self.uncovered.clear();
        self.uncovered.extend(
            smaller_states
                .iter()
                .filter(|state| !self.antichains[**state].covers(&self.nodes, macrostate)),
        );

        if self.uncovered.is_empty() {
            return ControlFlow::Continue(());
        }

        let node = self.nodes.len();
        self.nodes.push(PairNode {
            step,
            smaller: smaller_states.into(),
            bigger: macrostate.states().into(),
            num_antichains: self.uncovered.len(),
        });

        if smaller_distance < bigger_distance {
            return ControlFlow::Break(node);
        }

        for state in &self.uncovered {
            self.antichains[*state].insert(&mut self.nodes, macrostate, node);
        }

        self.stack.push(node);

        ControlFlow::Continue(())
    }
}

impl<K: Key> Automaton<K> {
    /// Whether `other` accepts every word that this automaton accepts.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let words = Nfa::universal(b"ab");
    /// assert!(Nfa::from_word(b"ab").is_included_in(&words));
    /// assert!(!Nfa::from_word(b"abc").is_included_in(&words));
    /// ```
    #[must_use]
    pub fn is_included_in(&self, other: &Automaton<K>) -> bool {
        self.is_included_in_with(other, InclusionOptions::default())
    }

    /// Does the same as [`is_included_in`](Automaton::is_included_in) with the given options.
    #[must_use]
    pub fn is_included_in_with(&self, other: &Automaton<K>, options: InclusionOptions) -> bool {
        self.find_word_not_in_with(other, options).is_none()
    }

    /// A word that this automaton accepts and `other` rejects, or `None` if there is no such word.
    ///
    /// The word need not be a shortest one.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let only_a = Nfa::from_word(b"a");
    /// let also_b = only_a.union(&Nfa::from_word(b"b"));
    ///
    /// assert_eq!(only_a.find_word_not_in(&also_b), None);
    /// assert_eq!(also_b.find_word_not_in(&only_a), Some(vec![Symbol::from('b')]));
    /// ```
    #[must_use]
    pub fn find_word_not_in(&self, other: &Automaton<K>) -> Option<Word> {
        self.find_word_not_in_with(other, InclusionOptions::default())
    }

    /// Does the same as [`find_word_not_in`](Automaton::find_word_not_in) with the given options.
    #[must_use]
    pub fn find_word_not_in_with(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Word> {
        self.find_run_in_difference(other, options)
            .map(|run| run.word)
    }

    /// An accepting run of this automaton over a word that `other` rejects, or `None` if there is no such word.
    ///
    /// The run has a step for every transition, even for one that reads nothing. Without these steps, its word is that
    /// of [`find_word_not_in`](Automaton::find_word_not_in).
    ///
    /// ```
    /// use mata_core::{Nfa, State, Symbol};
    ///
    /// let mut nfa = Nfa::from_word(b"a");
    /// nfa.delta.insert(1, Symbol::EPSILON, 2);
    /// nfa.finals = [2].into();
    ///
    /// let run = nfa.find_run_not_in(&Nfa::new()).unwrap();
    /// assert_eq!(run.path, [0, 1, 2].map(State::from));
    /// assert_eq!(run.word, [Symbol::from('a'), Symbol::EPSILON]);
    /// ```
    #[must_use]
    pub fn find_run_not_in(&self, other: &Automaton<K>) -> Option<Run> {
        self.find_run_not_in_with(other, InclusionOptions::default())
    }

    /// Does the same as [`find_run_not_in`](Automaton::find_run_not_in) with the given options.
    #[must_use]
    pub fn find_run_not_in_with(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Run> {
        self.find_run_in_difference(other, options)
            .map(|run| self.with_silent_steps(run, options.epsilon))
    }

    /// Whether the two automata accept the same words.
    #[must_use]
    pub fn is_equivalent_to(&self, other: &Automaton<K>) -> bool {
        self.is_equivalent_to_with(other, InclusionOptions::default())
    }

    /// Does the same as [`is_equivalent_to`](Automaton::is_equivalent_to) with the given options.
    #[must_use]
    pub fn is_equivalent_to_with(&self, other: &Automaton<K>, options: InclusionOptions) -> bool {
        self.find_distinguishing_word_with(other, options).is_none()
    }

    /// A word that only one of the two automata accepts, or `None` if they are equivalent.
    ///
    /// A word of this automaton takes precedence over a word of `other`. The word need not be a shortest one, which
    /// `((&a - &b) | &(&b - &a)).find_shortest_word()` gives for an [`Nfa`].
    ///
    /// ```
    /// use mata_core::nfa::Distinction;
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let [a, b] = [b"a", b"b"].map(|word| Nfa::from_word(word));
    /// let both = &a | &b;
    ///
    /// let word = vec![Symbol::from(b'b')];
    /// assert_eq!(a.find_distinguishing_word(&both), Some(Distinction::OnlySecond(word)));
    /// ```
    #[must_use]
    pub fn find_distinguishing_word(&self, other: &Automaton<K>) -> Option<Distinction<Word>> {
        self.find_distinguishing_word_with(other, InclusionOptions::default())
    }

    /// Does the same as [`find_distinguishing_word`](Automaton::find_distinguishing_word) with the given options.
    #[must_use]
    pub fn find_distinguishing_word_with(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Distinction<Word>> {
        Some(match self.find_distinction(other, options)? {
            Distinction::OnlyFirst(run) => Distinction::OnlyFirst(run.word),
            Distinction::OnlySecond(run) => Distinction::OnlySecond(run.word),
        })
    }

    /// An accepting run of one of the two automata over a word that the other one rejects, or `None` if they are
    /// equivalent.
    ///
    /// The run is like that of [`find_run_not_in`](Automaton::find_run_not_in), and the word that of
    /// [`find_distinguishing_word`](Automaton::find_distinguishing_word).
    #[must_use]
    pub fn find_distinguishing_run(&self, other: &Automaton<K>) -> Option<Distinction<Run>> {
        self.find_distinguishing_run_with(other, InclusionOptions::default())
    }

    /// Does the same as [`find_distinguishing_run`](Automaton::find_distinguishing_run) with the given options.
    #[must_use]
    pub fn find_distinguishing_run_with(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Distinction<Run>> {
        Some(match self.find_distinction(other, options)? {
            Distinction::OnlyFirst(run) => {
                Distinction::OnlyFirst(self.with_silent_steps(run, options.epsilon))
            }
            Distinction::OnlySecond(run) => {
                Distinction::OnlySecond(other.with_silent_steps(run, options.epsilon))
            }
        })
    }

    /// An accepting run of this automaton, but for its silent steps, over a word that `other` rejects.
    fn find_run_in_difference(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Run> {
        let [smaller, bigger] =
            [self, other].map(|automaton| NfaOperand::new(automaton, options.epsilon));

        smaller.find_run_not_in(&bigger, options.algorithm)
    }

    /// An accepting run of one of the two automata, but for its silent steps, over a word that the other one rejects.
    fn find_distinction(
        &self,
        other: &Automaton<K>,
        options: InclusionOptions,
    ) -> Option<Distinction<Run>> {
        let [first, second] =
            [self, other].map(|automaton| NfaOperand::new(automaton, options.epsilon));

        first
            .find_run_not_in(&second, options.algorithm)
            .map(Distinction::OnlyFirst)
            .or_else(|| {
                second
                    .find_run_not_in(&first, options.algorithm)
                    .map(Distinction::OnlySecond)
            })
    }
}

impl Nfa {
    /// Whether the automaton accepts every word over `symbols`.
    #[must_use]
    pub fn is_universal(&self, symbols: impl IntoIterator<Item: Into<Symbol>>) -> bool {
        self.is_universal_with(symbols, Epsilon::default())
    }

    /// Does the same as [`is_universal`](Nfa::is_universal), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn is_universal_with(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        epsilon: Epsilon,
    ) -> bool {
        self.find_rejected_word_with(symbols, epsilon).is_none()
    }

    /// A word over `symbols` that the automaton rejects, or `None` if there is none.
    ///
    /// The word need not be a shortest one.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 0)].into(),
    ///     initial: [0].into(),
    ///     finals: [0].into(),
    /// };
    ///
    /// assert!(nfa.is_universal(b"a"));
    /// assert_eq!(nfa.find_rejected_word(b"ab"), Some(vec![Symbol::from(b'b')]));
    /// ```
    #[must_use]
    pub fn find_rejected_word(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Option<Word> {
        self.find_rejected_word_with(symbols, Epsilon::default())
    }

    /// Does the same as [`find_rejected_word`](Nfa::find_rejected_word), where `epsilon` says which transitions read
    /// nothing. Their symbols are left out of `symbols`.
    #[must_use]
    pub fn find_rejected_word_with(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        epsilon: Epsilon,
    ) -> Option<Word> {
        self.without_epsilon(epsilon)
            .find_rejected_word_over(&epsilon.letters_in(symbols))
    }
}

impl IntervalNfa {
    /// Whether the automaton accepts every word over `symbols`.
    #[must_use]
    pub fn is_universal(&self, symbols: &IntervalSet) -> bool {
        self.is_universal_with(symbols, Epsilon::default())
    }

    /// Does the same as [`is_universal`](IntervalNfa::is_universal), where `epsilon` says which transitions read
    /// nothing.
    #[must_use]
    pub fn is_universal_with(&self, symbols: &IntervalSet, epsilon: Epsilon) -> bool {
        self.find_rejected_word_with(symbols, epsilon).is_none()
    }

    /// A word over `symbols` that the automaton rejects, or `None` if there is none.
    ///
    /// The word need not be a shortest one.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, Symbol};
    ///
    /// let nfa = IntervalNfa::universal([Interval::try_from('a'..='f')?]);
    /// assert!(nfa.is_universal(&['b', 'c'].into()));
    ///
    /// let symbols = [Interval::try_from('b'..='z')?].into();
    /// assert_eq!(nfa.find_rejected_word(&symbols), Some(vec![Symbol::from('g')]));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn find_rejected_word(&self, symbols: &IntervalSet) -> Option<Word> {
        self.find_rejected_word_with(symbols, Epsilon::default())
    }

    /// Does the same as [`find_rejected_word`](IntervalNfa::find_rejected_word), where `epsilon` says which transitions
    /// read nothing. Their symbols are left out of `symbols`.
    #[must_use]
    pub fn find_rejected_word_with(&self, symbols: &IntervalSet, epsilon: Epsilon) -> Option<Word> {
        self.without_epsilon(epsilon)
            .find_rejected_word_over(&epsilon.letters_in(symbols))
    }
}

impl<K: Key> Automaton<K> {
    /// Some word over `symbols` that is not accepted.
    ///
    /// Unlike [`find_rejected_word`](Nfa::find_rejected_word), it visits every set of states that a word leads to. The
    /// automaton is determinized only until the search meets a set of states without a final one. Transitions under
    /// other symbols are left out, and [`EPSILON`](crate::Symbol::EPSILON) is a symbol like the others.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let [a, b] = b"ab".map(Symbol::from);
    /// let nfa = Nfa::universal([a]);
    /// assert_eq!(nfa.find_rejected_word_by_determinization(&[a]), None);
    /// assert_eq!(nfa.find_rejected_word_by_determinization(&[a, b]), Some(vec![b]));
    /// ```
    #[doc(hidden)]
    #[must_use]
    pub fn find_rejected_word_by_determinization(&self, symbols: &[K]) -> Option<Word> {
        if !self.has_accepting_start() {
            return Some(Word::new());
        }

        let symbols = in_order::<K>(symbols);
        let initial = self.initial.to_sorted().into_boxed_slice();
        // The sets of states that were found, each with the step that led to it first.
        let mut steps: IndexMap<Box<[State]>, Step, FxBuildHasher> =
            IndexMap::from_iter([(initial, Step::root(0))]);

        let mut stack = vec![0];
        let mut lookup = K::Lookup::new(&self.delta);

        while let Some(parent) = stack.pop()
            && let Some((states, _)) = steps.get_index(parent)
        {
            lookup.start(states);

            for &key in &symbols {
                let mut rest = Some(key);

                while let Some(key) = rest {
                    let (part, targets) = lookup.first_part(key);
                    rest = key.rest_after(part);

                    if steps.contains_key(targets) {
                        continue;
                    }

                    let symbol = part.first_symbol();

                    if !self.is_accepting(targets) {
                        let mut word = word_to(parent, |set| steps[set]);
                        word.push(symbol);

                        return Some(word);
                    }

                    stack.push(steps.len());
                    steps.insert(targets.into(), Step { parent, symbol });
                }
            }
        }

        None
    }

    /// A rejected word over `symbols`, which are in increasing order, where no transition reads nothing.
    fn find_rejected_word_over(&self, symbols: &[K]) -> Option<Word> {
        if !self.has_accepting_start() {
            return Some(Word::new());
        }

        let initial = self.initial.to_sorted();
        let initial = Macrostate::new(&initial);

        // The sets of states that the automaton is in after some words.
        let mut nodes = vec![SetNode::new(initial, Step::root(0))];
        let mut stack = vec![0];
        let mut antichain = Antichain::default();
        antichain.insert(&mut nodes, initial, 0);

        let mut lookup = K::Lookup::new(&self.delta);

        while let Some(parent) = stack.pop() {
            let Some(states) = nodes[parent].set() else {
                continue;
            };

            lookup.start(states);

            for &key in symbols {
                let mut rest = Some(key);

                while let Some(key) = rest {
                    let (part, successors) = lookup.first_part(key);
                    rest = key.rest_after(part);
                    let symbol = part.first_symbol();

                    if !self.is_accepting(successors) {
                        let mut word = word_to(parent, |node| nodes[node].data);
                        word.push(symbol);

                        return Some(word);
                    }

                    let macrostate = Macrostate::new(successors);

                    if !antichain.covers(&nodes, macrostate) {
                        let node = nodes.len();
                        nodes.push(SetNode::new(macrostate, Step { parent, symbol }));
                        antichain.insert(&mut nodes, macrostate, node);
                        stack.push(node);
                    }
                }
            }
        }

        None
    }
}
