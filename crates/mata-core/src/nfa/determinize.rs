//! Determinization by a subset construction.
//!
//! A state of the DFA stands for the set of states in which the NFA can be after a word, a macrostate. The construction
//! starts with the initial states. It computes the targets of each macrostate under each symbol and looks them up among
//! the macrostates found so far. A set that is not there becomes a new state.
//!
//! The [classical](determinize_classically) construction walks the posts of all states of a macrostate at once. The one
//! in [`four_russians`] unites posts of small blocks of states, which it keeps. An automaton that is deterministic
//! already is only copied.
//!
//! A [reduction](Reduced) may come first. It merges states of the NFA, and its [`Pruner`] drops a state from a
//! macrostate if another state in it accepts all of its words.

mod four_russians;
mod numbering;
mod post_table;
mod symbol_classes;

use std::borrow::Cow;
use std::iter::FusedIterator;
use std::num::NonZeroU32;
use std::ops::{ControlFlow, Index, Range};
use std::{mem, slice};

use mata_types::collections::bits::{self, WORD_BITS};
use mata_types::collections::slices::{SliceTable, Slices};
use mata_types::ids::OptionalState;
use thiserror::Error;

use self::numbering::states_with;
use self::symbol_classes::SymbolClasses;
use super::Epsilon;
use super::chunk::{Chunk, Collector, intersects, of_sorted};
use crate::delta::{Entry, Post, StateUnion, SuccessorWalk};
use crate::simulation::{Relation, Simulation};
use crate::{
    Automaton, Delta, Interval, IntervalNfa, Key, LimitExceeded, Limits, Nfa, Renaming, State,
    Symbol,
};

/// A DFA has one initial state.
const NUM_INITIAL: usize = 1;

/// The number cannot be a [`BlockSize`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("block size must be 0 (automatic) or a power of two between 1 and 64, got {0}")]
pub struct InvalidBlockSize(u32);

/// How many states share a block in the [Four Russians construction](SubsetConstruction::FourRussians). It has an
/// effect on the speed only.
///
/// ```
/// use mata_core::nfa::BlockSize;
///
/// assert!(BlockSize::try_from(8).is_ok());
/// assert_eq!(BlockSize::try_from(0), Ok(BlockSize::AUTOMATIC));
/// assert!(BlockSize::try_from(12).is_err());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockSize(Option<NonZeroU32>);

impl BlockSize {
    /// It grows with the number of sets of states. This is the default.
    pub const AUTOMATIC: BlockSize = BlockSize(None);

    const ONE: BlockSize = BlockSize(Some(NonZeroU32::MIN));

    /// The number of states in a block when there are `num_macrostates` macrostates.
    #[inline]
    fn after(self, num_macrostates: usize) -> u32 {
        const MAX_AUTOMATIC: u32 = 32;

        if let Some(size) = self.0 {
            return size.get();
        }

        // There are no more patterns than macrostates to use them.
        let mut size = 1;

        while size < MAX_AUTOMATIC && (2 * size as usize) << (2 * size) <= num_macrostates {
            size *= 2;
        }

        size
    }
}

/// A power of two up to 64, or 0 for the automatic size.
impl TryFrom<u32> for BlockSize {
    type Error = InvalidBlockSize;

    fn try_from(size: u32) -> Result<BlockSize, InvalidBlockSize> {
        let size = NonZeroU32::new(size);

        if size.is_none_or(|size| size.is_power_of_two() && size.get() <= u64::BITS) {
            Ok(BlockSize(size))
        } else {
            Err(InvalidBlockSize(size.map_or(0, NonZeroU32::get)))
        }
    }
}

/// An algorithm for the subset construction.
///
/// Both build the same DFA, and copy an automaton that is deterministic already.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SubsetConstruction {
    /// Divides the states of the NFA into small blocks. The transitions of a set are put together from those of its
    /// blocks, and the result for a block is kept for the next sets. The name is that of a known method to compute with
    /// tables. This is the default, with an automatic block size.
    ///
    /// Over intervals, it works on the classes of an [`AlphabetPartition`](super::AlphabetPartition).
    FourRussians(BlockSize),
    /// Walks the transitions of all states of a set at the same time.
    ///
    /// After a [reduction](SubsetReduction), the other construction with blocks of one state is used instead.
    Classical,
}

impl SubsetConstruction {
    /// The size of the blocks after a reduction.
    fn block_size(self) -> BlockSize {
        match self {
            SubsetConstruction::FourRussians(block_size) => block_size,
            SubsetConstruction::Classical => BlockSize::ONE,
        }
    }
}

impl Default for SubsetConstruction {
    fn default() -> SubsetConstruction {
        SubsetConstruction::FourRussians(BlockSize::AUTOMATIC)
    }
}

/// What makes the NFA and the sets of its states smaller before and during a subset construction.
///
/// The DFA accepts the same language, usually with fewer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SubsetReduction {
    /// Useless states are removed and bisimilar states merged, and a set with a state that accepts all words over the
    /// used symbols has no other state. It takes little time.
    Bisimulation,
    /// States that simulate each other are merged too, and a set has no states that another one of its states
    /// simulates. The simulation may take longer than the construction without it.
    Simulation,
    /// [`Bisimulation`](SubsetReduction::Bisimulation) until the DFA has got so large that the time for the other way
    /// would have paid off, and then [`Simulation`](SubsetReduction::Simulation).
    Adaptive,
}

/// How a DFA is built from an NFA.
///
/// By default, it uses [`FourRussians`](SubsetConstruction::FourRussians) with an automatic block size and does not
/// reduce the automaton first. This is the fastest way for most automata.
///
/// ```
/// use mata_core::nfa::{Determinization, SubsetConstruction, SubsetReduction};
///
/// let options: Determinization = Determinization {
///     reduction: Some(SubsetReduction::Adaptive),
///     ..Determinization::default()
/// };
/// assert_ne!(options.construction, SubsetConstruction::Classical);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Determinization<'a, K = Symbol> {
    /// The algorithm.
    pub construction: SubsetConstruction,
    /// How the NFA is made smaller first. By default, it is not.
    pub reduction: Option<SubsetReduction>,
    /// The symbols that the DFA reads. Transitions of the NFA under other symbols are left out. By default, all symbols
    /// are kept.
    pub symbols: Option<&'a [K]>,
    /// Which transitions of the NFA read nothing. The DFA has no such transitions, even if `symbols` has their symbols.
    pub epsilon: Epsilon,
}

impl<K> Determinization<'_, K> {
    /// The default with [`EPSILON`](Symbol::EPSILON) as a symbol like the others.
    pub(crate) fn over_symbols() -> Self {
        Determinization {
            epsilon: Epsilon::Symbol,
            ..Determinization::default()
        }
    }
}

impl<K> Default for Determinization<'_, K> {
    fn default() -> Self {
        Determinization {
            construction: SubsetConstruction::default(),
            reduction: None,
            symbols: None,
            epsilon: Epsilon::default(),
        }
    }
}

/// The macrostates of a construction in the form in which it leaves them.
#[derive(Clone, Debug)]
pub(crate) enum Macrostates {
    /// Each has only one state.
    Singletons(Vec<State>),
    Sets(Slices<State>),
    /// Sets of numbers, with the state of each number.
    Numbers {
        sets: Slices<Chunk>,
        states: Vec<State>,
    },
}

impl Macrostates {
    /// The macrostates as chunks. The bits need not stand for the states with their numbers, but for the same state in
    /// all macrostates.
    pub(super) fn into_chunks(self) -> Slices<Chunk> {
        match self {
            Macrostates::Singletons(states) => states
                .into_iter()
                .map(|state| [Chunk::of(state.index())])
                .collect(),
            Macrostates::Sets(sets) => sets.iter().map(of_sorted).collect(),
            Macrostates::Numbers { sets, .. } => sets,
        }
    }
}

/// The set of states of an automaton that every state of its DFA stands for, as a sorted slice. Such a set is also
/// called a macrostate.
///
/// The sets are all different, and the number of a state is the position of its set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subsets {
    sets: Slices<State>,
}

impl Subsets {
    /// The number of sets, which is the number of states of the DFA.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sets.num_slices()
    }

    /// Whether there is no set. Every construction returns at least one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The set for `state`, or `None` if the DFA does not have this state.
    #[must_use]
    pub fn get(&self, state: impl Into<State>) -> Option<&[State]> {
        let state = state.into();
        (state.index() < self.len()).then(|| &self[state])
    }

    /// The sets in the order of the states of the DFA.
    #[inline]
    pub fn iter(&self) -> SubsetsIter<'_> {
        SubsetsIter {
            subsets: self,
            states: 0..self.len(),
        }
    }

    /// The states of all sets one after the other, and where each set ends.
    #[must_use]
    pub fn into_parts(self) -> (Vec<State>, Vec<usize>) {
        self.sets.into_parts()
    }
}

/// The set for a state of the DFA.
///
/// # Panics
///
/// If the DFA does not have the state. [`get`](Subsets::get) says so instead.
impl<S: Into<State>> Index<S> for Subsets {
    type Output = [State];

    #[inline]
    fn index(&self, state: S) -> &[State] {
        self.sets.get(state.into().index())
    }
}

impl<'a> IntoIterator for &'a Subsets {
    type Item = &'a [State];
    type IntoIter = SubsetsIter<'a>;

    #[inline]
    fn into_iter(self) -> SubsetsIter<'a> {
        self.iter()
    }
}

/// The caller gives a different set for every state.
impl From<Slices<State>> for Subsets {
    fn from(sets: Slices<State>) -> Subsets {
        Subsets { sets }
    }
}

impl From<Macrostates> for Subsets {
    fn from(macrostates: Macrostates) -> Subsets {
        let sets = match macrostates {
            Macrostates::Singletons(states) => states.into_iter().map(|state| [state]).collect(),
            Macrostates::Sets(sets) => sets,
            Macrostates::Numbers { sets, states } => {
                sets.iter().map(|set| states_with(set, &states)).collect()
            }
        };

        Subsets { sets }
    }
}

/// The sets of [`Subsets`] in the order of the states of the DFA.
#[derive(Clone, Debug)]
#[must_use = "an iterator does nothing until it is used"]
pub struct SubsetsIter<'a> {
    subsets: &'a Subsets,
    states: Range<usize>,
}

impl<'a> Iterator for SubsetsIter<'a> {
    type Item = &'a [State];

    #[inline]
    fn next(&mut self) -> Option<&'a [State]> {
        self.states.next().map(|state| self.subsets.sets.get(state))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.states.size_hint()
    }
}

impl ExactSizeIterator for SubsetsIter<'_> {}

impl FusedIterator for SubsetsIter<'_> {}

/// Is called with a DFA, its newest state and the macrostate of that state. The DFA is the same after the call.
type Discover<'a, K = Symbol> =
    &'a mut dyn FnMut(&mut Automaton<K>, State, &[State]) -> ControlFlow<()>;

impl<K: Key> Automaton<K> {
    /// Whether there is exactly one initial state, and at most one transition from every state under every symbol.
    ///
    /// This includes the states that no run reaches. [`EPSILON`](Symbol::EPSILON) is a symbol like the others here.
    #[inline]
    #[must_use]
    pub fn is_deterministic(&self) -> bool {
        self.initial.len() == 1 && self.delta.has_unique_targets()
    }

    /// A deterministic automaton for the same language.
    ///
    /// It has one initial state and at most one transition from each state under each symbol. It need not have a
    /// transition under every symbol, and it has none under [`EPSILON`](Symbol::EPSILON). Its states stand for the sets
    /// of states that the NFA can be in after reading a word, and all of them are reachable.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The words over a and b that end with a.
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 0), (0, b'b', 0), (0, b'a', 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// let dfa = nfa.determinize();
    /// assert!(dfa.is_deterministic());
    /// assert!(dfa.is_equivalent_to(&nfa));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize(&self) -> Automaton<K> {
        self.determinize_with(Determinization::default())
    }

    /// Does the same as [`determinize`](Automaton::determinize) with the given options.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize_with(&self, options: Determinization<'_, K>) -> Automaton<K> {
        Limits::unlimited(|limits| self.determinize_limited(options, limits))
    }

    /// Does the same as [`determinize`](Automaton::determinize), but gives up if the DFA exceeds one of `limits`.
    ///
    /// ```
    /// use mata_core::{LimitExceeded, Limits, Nfa};
    ///
    /// // The words over a and b with an a at the fourth place from the end. A DFA has to remember four symbols.
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(4);
    /// nfa.delta.extend([(0, 'a', 0), (0, 'b', 0), (0, 'a', 1)]);
    ///
    /// for state in 1..4 {
    ///     nfa.delta.extend(['a', 'b'].map(|symbol| (state, symbol, state + 1)));
    /// }
    ///
    /// let dfa = nfa.determinize_within(&Limits::new().max_states(16))?;
    /// assert_eq!(dfa.num_states(), 16);
    ///
    /// let too_large = LimitExceeded::States { max_states: 15 };
    /// assert_eq!(nfa.determinize_within(&Limits::new().max_states(15)).err(), Some(too_large));
    /// # Ok::<(), LimitExceeded>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn determinize_within(&self, limits: &Limits) -> Result<Automaton<K>, LimitExceeded> {
        self.determinize_limited(Determinization::default(), limits)
    }

    pub(super) fn determinize_limited(
        &self,
        options: Determinization<'_, K>,
        limits: &Limits,
    ) -> Result<Automaton<K>, LimitExceeded> {
        self.construct(options, limits).map(|(dfa, _)| dfa)
    }

    /// The result of [`determinize_with`](Automaton::determinize_with) and the set of states that each of its states
    /// stands for.
    ///
    /// A set leaves out the states that the NFA reaches only by transitions that read nothing.
    ///
    /// ```
    /// use mata_core::nfa::Determinization;
    /// use mata_core::{Nfa, State};
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 0), (0, b'a', 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// let (dfa, subsets) = nfa.determinize_with_subsets(Determinization::default());
    /// let start = dfa.initial[0];
    /// let after_a = dfa.delta[start].targets(b'a')[0];
    /// assert_eq!(subsets[start], [State::from(0)]);
    /// assert_eq!(subsets[after_a], [0, 1].map(State::from));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize_with_subsets(
        &self,
        options: Determinization<'_, K>,
    ) -> (Automaton<K>, Subsets) {
        let (dfa, macrostates) = Limits::unlimited(|limits| self.construct(options, limits));
        (dfa, macrostates.into())
    }

    /// The DFA within `limits` and its macrostates.
    pub(crate) fn construct(
        &self,
        options: Determinization<'_, K>,
        limits: &Limits,
    ) -> Result<(Automaton<K>, Macrostates), LimitExceeded> {
        let automaton = self.without_epsilon(options.epsilon);
        let symbols = options
            .symbols
            .map(|symbols| options.epsilon.letters_in(symbols));

        let symbols = symbols.as_deref();

        let (dfa, macrostates) = match (options.reduction, options.construction) {
            (Some(reduction), construction) => {
                K::run_on_symbols(&automaton, symbols, |nfa, symbols| {
                    let block_size = construction.block_size();
                    determinize_reduced(nfa, symbols, reduction, block_size, limits)
                })?
            }
            (None, SubsetConstruction::FourRussians(block_size))
                if !is_deterministic_under(&automaton, symbols) =>
            {
                K::run_on_symbols(&automaton, symbols, |nfa, symbols| {
                    let classes = SymbolClasses::new(&nfa.delta, symbols);
                    four_russians::determinize(nfa, &classes, block_size, limits, None)
                })?
            }
            (None, _) => automaton.construct_directly(symbols, limits, None)?,
        };

        dfa.check_limits(limits)?;

        Ok((dfa, macrostates))
    }

    /// The construction without tables, until `discover` stops it.
    fn construct_directly(
        &self,
        symbols: Option<&[K]>,
        limits: &Limits,
        discover: Option<Discover<'_, K>>,
    ) -> Result<(Automaton<K>, Macrostates), LimitExceeded> {
        if is_deterministic_under(self, symbols) {
            let (dfa, originals) = copy_reachable(self, symbols, limits, discover)?;
            Ok((dfa, Macrostates::Singletons(originals)))
        } else {
            let (dfa, sets) = determinize_classically(self, symbols, limits, discover)?;
            Ok((dfa, Macrostates::Sets(sets)))
        }
    }
}

impl Nfa {
    /// Determinizes until `discover` breaks, and returns the part of the DFA that was built.
    ///
    /// `discover` is called for every new state of the DFA with the DFA as it is then, the state and the set of states
    /// that it stands for. The first state is the initial one, and every other state comes right after the first
    /// transition to it. An automaton without transitions has only the initial state, for which there is no call.
    ///
    /// The options for a reduction are ignored, since `discover` sees sets of states of this automaton.
    ///
    /// ```
    /// use std::ops::ControlFlow;
    ///
    /// use mata_core::Nfa;
    /// use mata_core::nfa::Determinization;
    ///
    /// let mut nfa = Nfa::from_word(b"aaaaaaaaa");
    /// nfa.finals.insert(3);
    ///
    /// // It stops at the first final state.
    /// let dfa = nfa.determinize_while(Determinization::default(), |dfa, state, _| {
    ///     if dfa.finals.contains(state) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    /// });
    ///
    /// assert_eq!(dfa.num_states(), 4);
    /// assert!(dfa.accepts(b"aaa"));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize_while(
        &self,
        options: Determinization<'_>,
        mut discover: impl FnMut(&Nfa, State, &[State]) -> ControlFlow<()>,
    ) -> Nfa {
        let symbols = options
            .symbols
            .map(|symbols| options.epsilon.letters_in(symbols));

        self.without_epsilon(options.epsilon).construct_while(
            options.construction,
            symbols.as_deref(),
            &mut |dfa, state, macrostate| discover(dfa, state, macrostate),
        )
    }

    /// Does the same as [`determinize_while`](Automaton::determinize_while), but builds the DFA in the place of `dfa`,
    /// where `discover` sees it. [`EPSILON`](Symbol::EPSILON) is a symbol like the others. The caller sorts `symbols`.
    #[doc(hidden)]
    pub fn determinize_into(
        &self,
        dfa: &mut Nfa,
        construction: SubsetConstruction,
        symbols: Option<&[Symbol]>,
        discover: impl FnMut(&Nfa, State, &[State]) -> ControlFlow<()>,
    ) {
        let result = self.construct_while(construction, symbols, &mut in_place(dfa, discover));
        *dfa = result;
    }

    fn construct_while(
        &self,
        construction: SubsetConstruction,
        symbols: Option<&[Symbol]>,
        discover: Discover<'_>,
    ) -> Nfa {
        let (dfa, _) = Limits::unlimited(|limits| match construction {
            SubsetConstruction::FourRussians(block_size)
                if !is_deterministic_under(self, symbols) =>
            {
                // The transitions have to come in the order of the symbols.
                let classes = SymbolClasses::singletons(&self.delta, symbols);

                four_russians::determinize(self, &classes, block_size, limits, Some(discover))
            }
            _ => self.construct_directly(symbols, limits, Some(discover)),
        });

        dfa
    }

    /// A deterministic automaton for the same language, which is this one if it is deterministic.
    ///
    /// `epsilon` says which transitions read nothing. The result has none of them.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn into_dfa(mut self, epsilon: Epsilon) -> Nfa {
        self.drop_epsilon(epsilon);

        if self.is_deterministic() {
            self
        } else {
            self.determinize_with(Determinization::over_symbols())
        }
    }
}

impl IntervalNfa {
    /// Does the same as [`determinize_into`](Automaton::determinize_into) of an automaton over symbols.
    ///
    /// A transition to a new state is there under all symbols of its interval when `discover` is called for the state.
    #[doc(hidden)]
    pub fn determinize_into(
        &self,
        dfa: &mut IntervalNfa,
        symbols: Option<&[Interval]>,
        discover: impl FnMut(&IntervalNfa, State, &[State]) -> ControlFlow<()>,
    ) {
        let (result, _) = Limits::unlimited(|limits| {
            self.construct_directly(symbols, limits, Some(&mut in_place(dfa, discover)))
        });

        *dfa = result;
    }
}

/// Lets `discover` see the DFA in `place`.
fn in_place<K: Key>(
    place: &mut Automaton<K>,
    mut discover: impl FnMut(&Automaton<K>, State, &[State]) -> ControlFlow<()>,
) -> impl FnMut(&mut Automaton<K>, State, &[State]) -> ControlFlow<()> {
    move |dfa, state, macrostate| {
        mem::swap(dfa, place);
        let step = discover(place, state, macrostate);
        mem::swap(dfa, place);

        step
    }
}

/// Whether there is one initial state and at most one transition from each state under each of `symbols`, or under
/// every symbol if there is no such list.
fn is_deterministic_under<K: Key>(automaton: &Automaton<K>, symbols: Option<&[K]>) -> bool {
    automaton.initial.len() == 1
        && (automaton.delta.has_unique_targets()
            || symbols.is_some()
                && automaton.delta.posts().iter().flatten().all(|entry| {
                    entry.targets().len() <= 1 || entry.key().parts_in(symbols).next().is_none()
                }))
}

/// Copies the part of an automaton that [is deterministic](is_deterministic_under) which is reachable under `symbols`.
///
/// The result has the original of each state too.
fn copy_reachable<K: Key>(
    automaton: &Automaton<K>,
    symbols: Option<&[K]>,
    limits: &Limits,
    mut discover: Option<Discover<'_, K>>,
) -> Result<(Automaton<K>, Vec<State>), LimitExceeded> {
    let first = State::from(0);
    let mut dfa = Automaton::with_states(1);
    let mut originals = automaton.initial.to_vec();
    dfa.initial.insert(first);

    if automaton.is_accepting(&originals) {
        dfa.finals.insert(first);
    }

    if automaton.delta.is_empty()
        || discover
            .as_mut()
            .is_some_and(|discover| discover(&mut dfa, first, &originals).is_break())
    {
        return Ok((dfa, originals));
    }

    let mut copies = vec![OptionalState::NONE; automaton.num_states()];
    copies[originals[0]] = first.into();
    let mut moves = Vec::new();
    let mut num_done = 0;

    while let Some(&original) = originals.get(num_done) {
        limits.check_construction(originals.len(), NUM_INITIAL)?;
        let source = State::from_index(num_done);
        num_done += 1;

        for entry in &automaton.delta[original] {
            let Some(target) = entry.targets().first() else {
                continue;
            };

            for key in entry.key().parts_in(symbols) {
                if let Some(copy) = copies[*target].get() {
                    moves.push((key, copy));
                    continue;
                }

                let copy = State::from_index(originals.len());
                copies[*target] = copy.into();
                originals.push(*target);
                moves.push((key, copy));

                if automaton.finals.contains(*target) {
                    dfa.finals.insert(copy);
                }

                if let Some(discover) = &mut discover {
                    dfa.delta.allocate(originals.len());
                    dfa.delta.append_all_moves(source, &mut moves);

                    if discover(&mut dfa, copy, slice::from_ref(target)).is_break() {
                        return Ok((dfa, originals));
                    }
                }
            }
        }

        dfa.delta.append_all_moves(source, &mut moves);
    }

    Ok((dfa, originals))
}

/// Builds the DFA for the words over `symbols` by the classical construction until `discover` stops it.
///
/// The macrostates are sorted slices of states. The posts of the states of a macrostate are walked at the same time,
/// key by key.
///
/// The result has the macrostates in the order of their numbers too.
// As a part of its caller, it would be too long to have the steps of the walk inlined.
#[inline(never)]
fn determinize_classically<K: Key>(
    automaton: &Automaton<K>,
    symbols: Option<&[K]>,
    limits: &Limits,
    mut discover: Option<Discover<'_, K>>,
) -> Result<(Automaton<K>, Slices<State>), LimitExceeded> {
    let first = State::from(0);
    let mut dfa = Automaton::with_states(1);
    dfa.initial.insert(first);

    let initial = automaton.initial.to_sorted();
    let mut macrostates = SliceTable::new();
    macrostates.find_or_insert(&initial);

    if automaton.is_accepting(&initial) {
        dfa.finals.insert(first);
    }

    if automaton.delta.is_empty()
        || discover
            .as_mut()
            .is_some_and(|discover| discover(&mut dfa, first, &initial).is_break())
    {
        return Ok((dfa, macrostates.into_slices()));
    }

    let mut walk = K::Walk::new(&automaton.delta, symbols);
    let mut moves = Vec::new();
    let mut num_done = 0;

    while num_done < macrostates.num_slices() {
        limits.check_construction(macrostates.num_slices(), NUM_INITIAL)?;
        walk.start(macrostates.get(num_done));
        let source = State::from_index(num_done);
        num_done += 1;

        while let Some((key, macrostate)) = walk.next_key() {
            if macrostate.is_empty() {
                continue;
            }

            let (index, is_new) = macrostates.find_or_insert(macrostate);
            let target = State::from_index(index);
            moves.push((key, target));

            if !is_new {
                continue;
            }

            if automaton.is_accepting(macrostate) {
                dfa.finals.insert(target);
            }

            if let Some(discover) = &mut discover {
                dfa.delta.allocate(macrostates.num_slices());
                dfa.delta.append_all_moves(source, &mut moves);

                if discover(&mut dfa, target, macrostate).is_break() {
                    return Ok((dfa, macrostates.into_slices()));
                }
            }
        }

        dfa.delta.append_all_moves(source, &mut moves);
    }

    Ok((dfa, macrostates.into_slices()))
}

/// Removes the states that another state of the same set dominates.
///
/// A state may only be dominated by states that accept all words that it accepts. Then a set without its dominated
/// states accepts the same words, and the subset construction with such sets is right too (van Glabbeek and Ploeger,
/// 2008).
#[derive(Clone, Debug)]
struct Pruner {
    /// The dominators of each state, as sets of states.
    dominators: Slices<Chunk>,
    /// A bit for each state, set if it has dominators.
    is_dominated: Vec<u64>,
    /// A bit for each state of the set that is being pruned. It is zero between the calls.
    is_member: Vec<u64>,
    /// Memory for the result.
    pruned: Vec<Chunk>,
}

impl Pruner {
    /// The pruner for the given dominators of each state, or nothing if no state has any.
    ///
    /// Domination has to be a strict partial order.
    fn new(dominators: Slices<Chunk>) -> Option<Pruner> {
        let num_words = dominators.num_slices().div_ceil(WORD_BITS);
        let mut is_dominated = vec![0; num_words];

        for (state, dominators) in dominators.iter().enumerate() {
            if !dominators.is_empty() {
                bits::insert(&mut is_dominated, state);
            }
        }

        (dominators.num_items() > 0).then(|| Pruner {
            dominators,
            is_dominated,
            is_member: vec![0; num_words],
            pruned: Vec::new(),
        })
    }

    /// The states of the set that no other state of it dominates.
    #[inline]
    fn prune<'a>(&'a mut self, states: &'a [Chunk]) -> &'a [Chunk] {
        if !intersects(states, &self.is_dominated) {
            return states;
        }

        let is_member = self.is_member.as_mut_slice();

        for chunk in states {
            is_member[chunk.word] = chunk.bits;
        }

        let mut is_smaller = false;

        for (position, &chunk) in states.iter().enumerate() {
            let candidates = Chunk {
                bits: chunk.bits & self.is_dominated[chunk.word],
                ..chunk
            };

            // A dominated state may count as a dominator, because domination is transitive.
            let bits = candidates
                .states()
                .filter(|&state| intersects(self.dominators.get(state), is_member))
                .fold(chunk.bits, |bits, state| bits & !Chunk::of(state).bits);

            // Most sets lose no state, and then nothing is copied.
            if bits != chunk.bits && !is_smaller {
                is_smaller = true;
                self.pruned.clear();
                self.pruned.extend_from_slice(&states[..position]);
            }

            if is_smaller && bits != 0 {
                self.pruned.push(Chunk { bits, ..chunk });
            }
        }

        for chunk in states {
            is_member[chunk.word] = 0;
        }

        if is_smaller { &self.pruned } else { states }
    }

    /// Does the same as [`prune`](Pruner::prune) for a sorted set.
    fn prune_states(&mut self, states: &[State]) -> Vec<State> {
        let set = of_sorted(states);

        self.prune(&set)
            .iter()
            .flat_map(|chunk| chunk.states())
            .map(State::from_index)
            .collect()
    }
}

/// How the states of an automaton are merged and which of the merged states dominate others.
#[derive(Clone, Debug)]
struct Merger {
    renaming: Renaming,
    /// Knows the domination of the new states.
    pruner: Option<Pruner>,
}

impl Merger {
    /// Merges the states with the same item in `representative_of`, which is the smallest of them.
    ///
    /// `dominators` returns states that dominate a representative or are merged with it, in any order. Of these only
    /// the representatives matter.
    fn new<I: Iterator<Item = usize>>(
        representative_of: &[usize],
        dominators: impl Fn(usize) -> I,
    ) -> Merger {
        let labels = representative_of.iter().copied();
        let renaming = Renaming::merging(representative_of.len(), labels);
        // Every state is in a class.
        let class_of = renaming.new_states().flatten().collect::<Vec<_>>();

        let mut sets = Slices::new();
        let mut set = Vec::new();
        let mut collector = Collector::new(renaming.num_new_states());

        for state in renaming.representatives() {
            dominators(state.index())
                .filter(|&other| other != state.index() && representative_of[other] == other)
                .for_each(|other| collector.add(Chunk::of(class_of[other].index())));

            set.clear();
            collector.drain(|chunk| set.push(chunk));
            sets.push(set.iter().copied());
        }

        Merger {
            renaming,
            pruner: Pruner::new(sets),
        }
    }

    fn by_simulation(nfa: &Nfa) -> Merger {
        let simulation = nfa.simulation();
        let representative_of = simulation.symmetric_quotient_projection();

        match &simulation {
            Simulation::States(relation) => {
                Merger::new(&representative_of, |state| relation.row(state))
            }
            Simulation::Blocks(relation) => {
                let least = relation.least_elements();

                Merger::new(&representative_of, |state| {
                    let related = relation.related_blocks(relation.blocks()[state]);
                    related.iter().map(|block| least[block.index()])
                })
            }
        }
    }

    /// Uses only the universal states, which are the final states with a universal successor under every symbol. They
    /// are equivalent and dominate all other states.
    fn by_universal_states(nfa: &Nfa) -> Merger {
        let num_symbols = nfa.delta.used_keys().len();
        let mut universal = nfa.finals.to_vec();
        let mut is_universal = nfa
            .states()
            .map(|state| nfa.finals.contains(state))
            .collect::<Vec<_>>();

        loop {
            let num_candidates = universal.len();

            universal.retain(|state| {
                let covered = nfa.delta[*state].iter().filter(|entry| {
                    let mut targets = entry.targets().iter();
                    targets.any(|target| is_universal[*target])
                });

                let is_covered = covered.count() == num_symbols;
                is_universal[*state] = is_covered;

                is_covered
            });

            if universal.len() == num_candidates {
                break;
            }
        }

        let first = universal.iter().min().map(|state| state.index());
        let representative_of = is_universal
            .iter()
            .enumerate()
            .map(|(state, &is_universal)| first.filter(|_| is_universal).unwrap_or(state))
            .collect::<Vec<_>>();

        Merger::new(&representative_of, |_| first.into_iter())
    }
}

/// An automaton with the same language in which states are merged.
///
/// The automaton loses its useless states and all symbols but one of each class. Then states with the same language, as
/// far as a bisimulation or a simulation shows it, are merged. If a state accepts all words of another one, a
/// macrostate with both does not need the other one, which is what the [`Pruner`] is for. A bisimulation does not show
/// that, except for the states that accept all words.
#[derive(Clone, Debug)]
struct Reduced {
    /// It has transitions only under the least symbol of each class.
    nfa: Nfa,
    classes: SymbolClasses,
    /// The original state that each state stands for, in increasing order.
    originals: Vec<State>,
    pruner: Option<Pruner>,
}

impl Reduced {
    /// Reduces the automaton for the words over `symbols`. The merger gets an automaton without bisimilar states.
    fn new(nfa: &Nfa, symbols: Option<&[Symbol]>, merger: impl FnOnce(&Nfa) -> Merger) -> Reduced {
        let mut nfa = Cow::Borrowed(nfa);

        if let Some(symbols) = symbols {
            nfa.to_mut().keep_symbols(symbols);
        }

        let useful = Renaming::keeping(&nfa.useful_marks(&nfa.initial, &nfa.finals));

        if !useful.is_identity() {
            nfa.to_mut().rename(&useful);
        }

        let classes = SymbolClasses::new(&nfa.delta, None);

        if !classes.are_singletons() {
            let posts = nfa.delta.posts().iter().map(|post| {
                let mut kept = Post::with_capacity(post.len().min(classes.len()));

                for (class, targets) in classes.targets(post) {
                    kept.push(Entry::from_sorted(classes.representative(class), targets));
                }

                kept
            });

            nfa = Cow::Owned(nfa.with_delta(Delta::from_posts(posts.collect())));
        }

        let bisimilar = nfa.bisimulation();
        let nfa = nfa.merged(&bisimilar);
        let Merger {
            renaming,
            mut pruner,
        } = merger(&nfa);
        let mut union = StateUnion::new();

        // Pruned here once, the targets need no pruning in each macrostate again.
        let nfa = match &mut pruner {
            Some(pruner) => nfa.quotient(&renaming, |entry| {
                let targets = entry.targets().iter();
                let targets = union.collect(targets.map(|target| renaming.class_of(*target)));

                Entry::from_sorted(entry.key(), &pruner.prune_states(targets))
            }),
            None => nfa.merged(&renaming),
        };

        let originals = useful
            .then(&bisimilar)
            .and_then(|classes| classes.then(&renaming))
            .expect("each renaming is for the automaton after the one before it")
            .representatives()
            .collect();

        Reduced {
            nfa,
            classes,
            originals,
            pruner,
        }
    }

    /// How many states a DFA may have before the simulation would have been cheaper than its construction.
    ///
    /// The simulation takes about as many steps as the square of the states and the transitions to the power of 3/2.
    fn simulation_budget(&self) -> usize {
        const MIN: usize = 1_000;
        const MAX: u128 = 1_000_000_000;
        /// Steps of the simulation that take as long as one word or class of a macrostate.
        const STEPS_PER_UNIT: u128 = 10;

        let num_states = self.nfa.num_states();
        let [states, transitions] =
            [num_states, self.nfa.delta.num_transitions()].map(|count| count as u128);

        let steps = transitions.pow(3).isqrt() + states.pow(2);
        let units = (self.classes.len() + num_states.div_ceil(WORD_BITS)).max(1) as u128;
        let budget = (steps / (STEPS_PER_UNIT * units)).min(MAX);

        MIN + usize::try_from(budget).expect("the budget has 30 bits")
    }

    fn determinize(
        mut self,
        block_size: BlockSize,
        limits: &Limits,
    ) -> Result<(Nfa, Macrostates), LimitExceeded> {
        let (dfa, sets) = four_russians::determinize_pruned(
            &self.nfa,
            &self.classes,
            block_size,
            self.pruner.as_mut(),
            limits,
        )?;

        let macrostates = Macrostates::Numbers {
            sets,
            states: self.originals,
        };

        Ok((dfa, macrostates))
    }
}

/// Builds the DFA for the words over `symbols` from a smaller automaton.
///
/// The macrostates have one of the states of `nfa` for all that were merged.
fn determinize_reduced(
    nfa: &Nfa,
    symbols: Option<&[Symbol]>,
    reduction: SubsetReduction,
    block_size: BlockSize,
    limits: &Limits,
) -> Result<(Nfa, Macrostates), LimitExceeded> {
    if reduction != SubsetReduction::Simulation {
        let reduced = Reduced::new(nfa, symbols, Merger::by_universal_states);

        if reduction == SubsetReduction::Bisimulation {
            return reduced.determinize(block_size, limits);
        }

        let budget = reduced
            .simulation_budget()
            .min(limits.most_states(NUM_INITIAL));

        if let Ok(result) = reduced.determinize(block_size, &Limits::new().max_states(budget)) {
            return Ok(result);
        }
    }

    Reduced::new(nfa, symbols, Merger::by_simulation).determinize(block_size, limits)
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn entries_without_targets() {
        let [p, q] = [0, 1].map(State::from);
        let [a, b] = [0, 1].map(Symbol::new);
        let post = |targets: &[State]| {
            let mut post = Post::new();
            post.append(2, [Entry::from_sorted(a, targets), Entry::new(b)]);

            post
        };

        let mut nfa = Nfa::new();
        nfa.delta.push(post(&[p, q]));
        nfa.delta.push(post(&[q]));
        nfa.initial.insert(p);

        for construction in [SubsetConstruction::Classical, SubsetConstruction::default()] {
            let (dfa, subsets) = nfa.determinize_with_subsets(Determinization {
                construction,
                ..Determinization::default()
            });

            assert!(subsets.iter().eq([&[p][..], &[p, q]]));
            assert_eq!(dfa.delta[p].moves().collect::<Vec<_>>(), [(a, q)]);
            assert_eq!(dfa.delta[q].moves().collect::<Vec<_>>(), [(a, q)]);
        }
    }

    /// The words with a 1 at the fourth position from the end, whose smallest DFA has 16 states.
    fn fourth_from_end() -> Nfa {
        let states = [0, 1, 2, 3, 4].map(State::from);
        let [zero, one] = [0, 1].map(Symbol::new);
        let mut nfa = Nfa::new();
        nfa.delta.insert(states[0], zero, states[0]);
        nfa.delta.insert(states[0], one, states[0]);
        nfa.delta.insert(states[0], one, states[1]);

        for &[source, target] in states[1..].array_windows() {
            nfa.delta.insert(source, zero, target);
            nfa.delta.insert(source, one, target);
        }

        nfa.initial.insert(states[0]);
        nfa.finals.insert(states[4]);

        nfa
    }

    #[test]
    fn limit() {
        let nfa = fourth_from_end();

        for reduction in [
            SubsetReduction::Bisimulation,
            SubsetReduction::Simulation,
            SubsetReduction::Adaptive,
        ] {
            let num_states = |max_states| {
                let limits = Limits::new().max_states(max_states);
                let result =
                    determinize_reduced(&nfa, None, reduction, BlockSize::AUTOMATIC, &limits);

                result.map(|(dfa, _)| dfa.num_states())
            };

            assert_eq!(num_states(16), Ok(16));
            assert_eq!(
                num_states(15),
                Err(LimitExceeded::States { max_states: 15 })
            );
        }
    }

    #[test]
    fn no_domination() {
        assert!(Pruner::new(Slices::from_iter([[]; 3])).is_none());
    }

    /// A state is dominated by its multiples, which is a strict partial order.
    #[test]
    fn multiples() {
        const NUM_STATES: u16 = 200;
        let is_dominated =
            |state: u16, by: u16| state > 0 && by > state && by.is_multiple_of(state);

        let dominators = (0..NUM_STATES).map(|state| {
            let others = (0..NUM_STATES).filter(|&other| is_dominated(state, other));
            of_sorted(&others.map(State::from).collect::<Vec<_>>())
        });

        let mut pruner = Pruner::new(dominators.collect()).unwrap();
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for _ in 0..500 {
            let density = rng.random_range(0.0..0.3);
            let states = (0..NUM_STATES)
                .filter(|_| rng.random_bool(density))
                .collect::<Vec<_>>();

            let expected = states
                .iter()
                .filter(|&&state| !states.iter().any(|&other| is_dominated(state, other)))
                .map(|&state| State::from(state))
                .collect::<Vec<_>>();

            let states = states.into_iter().map(State::from).collect::<Vec<_>>();
            assert_eq!(pruner.prune_states(&states), expected);
        }
    }
}
