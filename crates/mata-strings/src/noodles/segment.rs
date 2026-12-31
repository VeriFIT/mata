//! Where a segment automaton is cut into its segments, and the parts of them that noodles consist of.
//!
//! A breadth-first search counts the delimiters before each state, which gives the segment of the state. A noodle
//! enters a segment in one state and leaves it in another one. For every state where a segment can end, the runs to it
//! are cut out and reduced once, and all noodles that leave the segment there share the result.

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, Range};
use std::sync::Arc;
use std::{mem, ptr, slice};

use mata_core::delta::Post;
use mata_core::nfa::{Direction, Predecessors};
use mata_core::{
    Automaton, Delta, Key, Nfa, Renaming, SparseSet, State, Symbol, Transducer, Transition,
};
use mata_types::ids::OptionalState;
use rustc_hash::FxHashMap;

use self::sealed::Sealed;
use super::NoodleKey;

/// The transitions of one state in the cut after `segment`.
#[derive(Clone, Debug, Default)]
struct StateCuts {
    segment: usize,
    range: Range<usize>,
}

/// A state that the search has met.
#[derive(Clone, Copy)]
struct Visit {
    state: State,
    segment: usize,
    /// The row of the numbers of delimiters before the state.
    count_row: usize,
}

/// Where a segment automaton is cut into its segments.
///
/// A state belongs to the segment in which a breadth-first search meets it first, so the segments exist for any
/// automaton. For one that is not a segment automaton, they mean little.
///
/// ```
/// use mata_strings::noodles::Segmentation;
/// use mata_core::{Nfa, Symbol, Transition};
///
/// let mut nfa = Nfa::new();
/// nfa.delta.insert(0, 'a', 0);
/// nfa.delta.insert(0, Symbol::EPSILON, 1);
/// nfa.initial.insert(0);
/// nfa.finals.insert(1);
///
/// let segmentation = Segmentation::new(&nfa, [Symbol::EPSILON]);
/// assert_eq!(segmentation.cuts(), [[Transition::new(0, Symbol::EPSILON, 1)]]);
/// assert_eq!(segmentation.counts(1), Some(&[1][..]));
///
/// let first = segmentation.segment(&nfa, 0).unwrap();
/// assert!(first.finals.contains(0));
/// assert_eq!(first.delta.num_transitions(), 1);
/// assert!(segmentation.segment(&nfa, 2).is_none());
/// ```
#[derive(Clone, Debug)]
pub struct Segmentation {
    /// Sorted, each of them once.
    delimiters: Vec<Symbol>,
    /// The transitions under delimiters from every segment but the last to the next one.
    cuts: Vec<Vec<Transition>>,
    /// For every state where its transitions are in `cuts`.
    cuts_of_states: Vec<StateCuts>,
    /// Rows of numbers, one for each delimiter. The first row, all zeros, belongs to the initial states.
    counts: Vec<Vec<u32>>,
    /// For every state to which a transition leads its row in `counts`.
    count_rows: Vec<Option<usize>>,
    /// Whether a run leads to each state.
    is_reachable: Vec<bool>,
}

impl Segmentation {
    /// Finds the transitions under `delimiters`, given in any order, and the segments that they connect.
    ///
    /// An interval can have delimiters and other symbols. Its transitions then count as one for each of its delimiters
    /// and as others for the symbols between them.
    #[must_use]
    pub fn new<K: Key>(
        automaton: &Automaton<K>,
        delimiters: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Segmentation {
        let mut delimiters = delimiters.into_iter().map(Into::into).collect::<Vec<_>>();
        delimiters.sort_unstable();
        delimiters.dedup();

        Segmentation::between(automaton, delimiters)
    }

    /// The segments between the sorted `delimiters`.
    fn between<K: Key>(automaton: &Automaton<K>, delimiters: Vec<Symbol>) -> Segmentation {
        let num_states = automaton.num_states();
        let mut segmentation = Segmentation {
            cuts: Vec::new(),
            cuts_of_states: vec![StateCuts::default(); num_states],
            counts: vec![vec![0; delimiters.len()]],
            count_rows: vec![None; num_states],
            is_reachable: vec![false; num_states],
            delimiters,
        };

        let mut queue = VecDeque::new();

        for &state in &automaton.initial {
            segmentation.is_reachable[state] = true;
            queue.push_back(Visit {
                state,
                segment: 0,
                count_row: 0,
            });
        }

        while let Some(visit) = queue.pop_front() {
            for entry in &automaton.delta[visit.state] {
                let last = entry.key().last_symbol();
                let mut rest = Some(entry.key().first_symbol());

                // A part is one delimiter or all symbols before the next one.
                while let Some(symbol) = rest {
                    let position = segmentation.delimiters.binary_search(&symbol);

                    let next = match position {
                        Ok(index) => segmentation.cut(visit, index, entry.targets()),
                        Err(_) => visit,
                    };

                    for &state in entry.targets() {
                        segmentation.count_rows[state] = Some(next.count_row);

                        if !mem::replace(&mut segmentation.is_reachable[state], true) {
                            queue.push_back(Visit { state, ..next });
                        }
                    }

                    rest = if symbol == last {
                        None
                    } else if let Err(index) = position {
                        let delimiter = segmentation.delimiters.get(index).copied();
                        delimiter.filter(|&delimiter| delimiter <= last)
                    } else {
                        Some(Symbol::new(symbol.value() + 1))
                    };
                }
            }
        }

        segmentation
    }

    /// Adds the transitions from `visit` to `targets` under the delimiter number `index` to a cut and returns where
    /// they lead.
    fn cut(&mut self, visit: Visit, index: usize, targets: &[State]) -> Visit {
        if visit.segment == self.cuts.len() {
            self.cuts.push(Vec::new());
        }

        let cut = &mut self.cuts[visit.segment];
        let start = cut.len();
        let symbol = self.delimiters[index];
        let targets = targets.iter();
        cut.extend(targets.map(|&target| Transition::new(visit.state, symbol, target)));

        // The transitions of a state come one after the other, as it is visited once.
        let of_state = &mut self.cuts_of_states[visit.state];

        if of_state.range.is_empty() {
            *of_state = StateCuts {
                segment: visit.segment,
                range: start..cut.len(),
            };
        } else {
            of_state.range.end = cut.len();
        }

        let mut counts = self.counts[visit.count_row].clone();
        counts[index] += 1;
        self.counts.push(counts);

        Visit {
            segment: visit.segment + 1,
            count_row: self.counts.len() - 1,
            ..visit
        }
    }

    /// The number of segments, which is at least one.
    #[must_use]
    pub fn num_segments(&self) -> usize {
        self.cuts.len() + 1
    }

    /// The transitions under delimiters from every segment but the last to the next one, in the order of the search.
    #[must_use]
    pub fn cuts(&self) -> &[Vec<Transition>] {
        &self.cuts
    }

    /// The transitions from `state` under delimiters.
    #[must_use]
    pub fn cuts_from(&self, state: impl Into<State>) -> &[Transition] {
        self.cuts_of_states
            .get(state.into().index())
            .filter(|cuts| !cuts.range.is_empty())
            .map_or(&[], |cuts| &self.cuts[cuts.segment][cuts.range.clone()])
    }

    /// How often a run reads each of the delimiters before it comes to `state`. The delimiter with the lowest number is
    /// first.
    ///
    /// If runs disagree, the last transition that the search found decides. The result is `None` for a state to which
    /// no transition leads from a reachable state.
    #[must_use]
    pub fn counts(&self, state: impl Into<State>) -> Option<&[u32]> {
        let row = (*self.count_rows.get(state.into().index())?)?;
        Some(&self.counts[row])
    }

    /// For every state whether a run leads to it.
    pub(super) fn reachable_marks(&self) -> &[bool] {
        &self.is_reachable
    }

    /// The result of [`counts`](Segmentation::counts), or zeros if there is none or no state.
    pub(super) fn counts_or_zeros(&self, state: Option<State>) -> &[u32] {
        state
            .and_then(|state| self.counts(state))
            .unwrap_or(&self.counts[0])
    }

    /// The segment number `index` of `automaton`, which is the automaton that was cut.
    ///
    /// Its states have the same numbers as before. The initial ones are those to which the cut before the segment
    /// leads, and the final ones are those that the cut after it leaves. Only the transitions that can be reached are
    /// there.
    ///
    /// The result is `None` if there are not so many segments or if `automaton` has another number of states.
    #[must_use]
    pub fn segment<K: Key>(&self, automaton: &Automaton<K>, index: usize) -> Option<Automaton<K>> {
        if automaton.num_states() != self.count_rows.len() || index >= self.num_segments() {
            return None;
        }

        let ends = |outer: &SparseSet, cut: Option<usize>, end: fn(&Transition) -> State| {
            let Some(cut) = cut else {
                return outer.clone();
            };

            let mut states = SparseSet::new();
            states.extend_domain(outer.domain_size());
            states.extend(self.cuts[cut].iter().map(end));

            states
        };

        let cut_after = Some(index).filter(|&index| index < self.cuts.len());
        let initial = ends(&automaton.initial, index.checked_sub(1), |cut| cut.target);
        let finals = ends(&automaton.finals, cut_after, |cut| cut.source);

        let mut delta = Delta::with_states(automaton.delta.num_states());
        let posts = delta.posts_mut();
        let mut is_reached = vec![false; automaton.num_states()];
        let mut stack = initial.to_vec();

        for state in &initial {
            is_reached[*state] = true;
        }

        while let Some(state) = stack.pop() {
            let post = &automaton.delta[state];

            if post.is_empty() {
                continue;
            }

            let copy = &mut posts[state];
            *copy = self.without_cuts(state, index, post);

            for target in copy.successors() {
                if !mem::replace(&mut is_reached[target], true) {
                    stack.push(target);
                }
            }
        }

        Some(Automaton {
            delta,
            initial,
            finals,
        })
    }

    /// The transitions of `state` that stay in the segment.
    fn without_cuts<K: Key>(&self, state: State, segment: usize, post: &Post<K>) -> Post<K> {
        let mut kept = post.clone();
        let cuts = &self.cuts_of_states[state];

        if !cuts.range.is_empty() && cuts.segment == segment {
            for &delimiter in &self.delimiters {
                kept.take(delimiter);
            }
        }

        kept
    }
}

mod sealed {
    use mata_core::{Automaton, Transducer};

    use super::NoodleKey;

    pub trait Sealed: Clone {}

    impl<K: NoodleKey> Sealed for Automaton<K> {}

    impl<K: NoodleKey> Sealed for Transducer<K> {}
}

/// What noodles can split, and what their segments are parts of.
///
/// This is an automaton or a transducer, over symbols or over intervals. There can be no others.
pub trait SegmentAutomaton: Sealed {
    /// What the transitions are labelled with.
    type Key: Key;

    /// The states and the transitions.
    #[must_use]
    fn automaton(&self) -> &Automaton<Self::Key>;

    /// A part of this automaton. The first states of `part` stand for the states of `origins`, and the others are new.
    #[doc(hidden)]
    #[must_use]
    fn with_part(
        &self,
        part: Automaton<Self::Key>,
        origins: impl IntoIterator<Item = State>,
    ) -> Self;

    /// Merges states with the same meaning, and returns the new number of every state.
    ///
    /// Whatever a state accepts, the state with its new number accepts, too.
    #[must_use]
    fn reduced(&self) -> (Self, Renaming);

    /// Replaces several initial states by one new state.
    fn unify_initial(&mut self);
}

impl<K: NoodleKey> SegmentAutomaton for Automaton<K> {
    type Key = K;

    fn automaton(&self) -> &Automaton<K> {
        self
    }

    fn with_part(&self, part: Automaton<K>, _: impl IntoIterator<Item = State>) -> Automaton<K> {
        part
    }

    fn reduced(&self) -> (Automaton<K>, Renaming) {
        K::reduce_by_simulation(self, Direction::Forward)
    }

    fn unify_initial(&mut self) {
        Automaton::unify_initial(self);
    }
}

impl<K: NoodleKey> SegmentAutomaton for Transducer<K> {
    type Key = K;

    fn automaton(&self) -> &Automaton<K> {
        Transducer::automaton(self)
    }

    fn with_part(
        &self,
        part: Automaton<K>,
        origins: impl IntoIterator<Item = State>,
    ) -> Transducer<K> {
        Transducer::with_part(self, part, origins)
    }

    fn reduced(&self) -> (Transducer<K>, Renaming) {
        K::reduce_transducer(self)
    }

    fn unify_initial(&mut self) {
        Transducer::unify_initial(self);
    }
}

/// One segment of a noodle.
///
/// It accepts the words that lead from `initial` to a final state of `automaton`. All segments that end in the same
/// final state of a segment automaton share one automaton, because the parts of it that they need overlap almost
/// completely. Its own initial states mean nothing here.
#[derive(Clone, Copy, Debug)]
pub struct NoodleSegment<P = Arc<Nfa>> {
    automaton: P,
    initial: State,
}

impl<P> NoodleSegment<P> {
    /// The shared automaton. In that of a segment of a noodle, a run from every state reaches a final one, unless the
    /// segment has no words. Then it is one state that is not final.
    #[must_use]
    pub fn automaton(&self) -> &P {
        &self.automaton
    }

    /// The state where the runs start.
    #[must_use]
    pub fn initial(&self) -> State {
        self.initial
    }
}

impl<P: Deref<Target: SegmentAutomaton>> NoodleSegment<P> {
    /// The words that lead from `initial` to a final state of `automaton`, if the automaton has this state.
    #[must_use]
    pub fn new(automaton: P, initial: impl Into<State>) -> Option<NoodleSegment<P>> {
        let initial = initial.into();
        let has_state = initial.index() < automaton.automaton().num_states();

        has_state.then_some(NoodleSegment { automaton, initial })
    }

    /// The segment as an automaton of its own, without the states that it does not reach.
    #[must_use]
    pub fn to_automaton(&self) -> P::Target {
        let automaton = self.automaton.automaton();
        let initial = SparseSet::from([self.initial]);
        let (part, renaming) = automaton.trimmed_between(&initial, &automaton.finals);

        self.automaton.with_part(part, renaming.representatives())
    }

    /// Whether the empty word is accepted and no other one.
    #[must_use]
    pub fn accepts_only_empty_word(&self) -> bool {
        let automaton = self.automaton.automaton();
        automaton.finals.contains(self.initial) && automaton.delta[self.initial].is_empty()
    }
}

/// Segments are equal if they start in the same state of one shared automaton. Two automata are never the same here, even
/// if they look alike.
impl<P: Deref<Target: Sized>> PartialEq for NoodleSegment<P> {
    fn eq(&self, other: &NoodleSegment<P>) -> bool {
        ptr::eq(&raw const *self.automaton, &raw const *other.automaton)
            && self.initial == other.initial
    }
}

impl<P: Deref<Target: Sized>> Eq for NoodleSegment<P> {}

impl<P: Deref<Target: Sized>> Hash for NoodleSegment<P> {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        ptr::hash(&raw const *self.automaton, hasher);
        self.initial.hash(hasher);
    }
}

/// Keeps the automata that segments of noodles share.
pub trait SegmentStore<A> {
    /// A reference to a stored automaton.
    type Stored: Clone + Deref<Target = A>;

    /// Stores an automaton.
    fn store(&mut self, automaton: A) -> Self::Stored;
}

/// The store in which every automaton stays as long as there is a segment with it.
#[derive(Clone, Copy, Debug, Default)]
pub struct SharedSegments;

impl<A> SegmentStore<A> for SharedSegments {
    type Stored = Arc<A>;

    fn store(&mut self, automaton: A) -> Arc<A> {
        Arc::new(automaton)
    }
}

/// The two states between which a noodle passes through a segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ends {
    /// The initial state, but nothing in the first segment, where a noodle has all initial states.
    pub initial: Option<State>,
    /// The final state, but nothing in the last segment, where a noodle has all final states.
    pub last: Option<State>,
}

/// A part of a segment.
#[derive(Clone, Copy, Debug)]
pub struct SegmentPart<P> {
    /// The states between which the segment was cut out.
    pub ends: Ends,
    /// The words between them.
    pub segment: NoodleSegment<P>,
}

type SegmentsByInitial<P> = FxHashMap<Option<State>, NoodleSegment<P>>;

/// Trims one automaton to one final state after the other.
///
/// The states that can be reached and the transitions into each state are found only once, so a call takes time for the
/// states of its result and not for those of the whole automaton.
struct Trimmer<A> {
    whole: A,
    /// The final states that can be reached.
    finals: Vec<State>,
    /// The sources of the transitions from reachable states.
    predecessors: Predecessors,
    /// The states that the last call kept, which are the states of its result with their old numbers.
    kept: Vec<State>,
    /// The new number of every state that the last call kept.
    new_states: Vec<OptionalState>,
}

impl<A: SegmentAutomaton> Trimmer<A> {
    /// Trims `whole`, in which runs lead to the states with a mark in `is_reachable`.
    fn new(whole: A, is_reachable: &[bool]) -> Trimmer<A> {
        let automaton = whole.automaton();
        let finals = automaton.finals.iter().copied();

        Trimmer {
            finals: finals.filter(|&state| is_reachable[state]).collect(),
            predecessors: automaton.predecessors_among(is_reachable),
            kept: Vec::new(),
            new_states: vec![OptionalState::NONE; automaton.num_states()],
            whole,
        }
    }

    /// The part on the runs to `last`, or to any final state without it. The result is nothing if there are no runs.
    ///
    /// It is what [`trim`](Automaton::trim) would leave if there were no other final states.
    fn trim(&mut self, last: Option<State>) -> Option<A> {
        for state in self.kept.drain(..) {
            self.new_states[state] = OptionalState::NONE;
        }

        self.find_kept(last);

        let automaton = self.whole.automaton();
        let is_initial = |state: &&State| automaton.initial.contains(**state);
        let initial = self
            .kept
            .iter()
            .filter(is_initial)
            .filter_map(|&state| self.new_state(state))
            .collect::<SparseSet>();

        if initial.is_empty() {
            return None;
        }

        let finals = last.as_ref().map_or(&*self.finals, slice::from_ref);
        let mut delta = Delta::default();
        delta.reserve(self.kept.len());

        for &state in &self.kept {
            let post = automaton.delta[state].renamed(|state| self.new_state(state));
            delta.push(post);
        }

        let part = Automaton {
            delta,
            initial,
            finals: finals
                .iter()
                .filter_map(|&state| self.new_state(state))
                .collect(),
        };

        Some(self.whole.with_part(part, self.kept.iter().copied()))
    }

    /// The number of `state` in the last result, or nothing if it is not there.
    fn new_state(&self, state: State) -> Option<State> {
        self.new_states[state].get()
    }

    /// Finds the reachable states from which a run leads to `last`, or to any final state, and numbers them.
    fn find_kept(&mut self, last: Option<State>) {
        let finals = last.as_ref().map_or(&*self.finals, slice::from_ref);

        let mut keep = |state: State, kept: &mut Vec<State>| {
            let new_state = &mut self.new_states[state];

            // Any number will do until all states are found.
            if new_state.is_none() {
                *new_state = state.into();
                kept.push(state);
            }
        };

        for &state in finals {
            keep(state, &mut self.kept);
        }

        let mut num_done = 0;

        while let Some(&state) = self.kept.get(num_done) {
            num_done += 1;

            for &source in self.predecessors.of(state) {
                keep(source, &mut self.kept);
            }
        }

        if last.is_some() {
            self.kept.sort_unstable();
        } else {
            // There can be many states, and a look at all of them happens only once.
            let is_kept = |state: &State| self.new_state(*state).is_some();
            let kept = self.whole.automaton().states().filter(is_kept);
            self.kept = kept.collect();
        }

        for (new, &old) in self.kept.iter().enumerate() {
            self.new_states[old] = State::from_index(new).into();
        }
    }
}

/// The parts of segments that lie side by side in one automaton, each of them built when a noodle needs it first.
///
/// No run leads from one segment to another one. The initial states of the automaton are those where runs enter a
/// segment.
pub(super) struct Parts<A: SegmentAutomaton, T: SegmentStore<A>> {
    trimmer: Trimmer<A>,
    /// For every end the segments that lead there, by the state where noodles enter them.
    segments: FxHashMap<Option<State>, SegmentsByInitial<T::Stored>>,
    /// The numbers of states of segments, by their ends in the whole automaton and in their own.
    sizes: FxHashMap<(Option<State>, State), usize>,
    /// The states that the last search found.
    reached: SparseSet,
}

impl<A: SegmentAutomaton, T: SegmentStore<A>> Parts<A, T> {
    /// The parts of `whole`, in which runs lead to the states with a mark in `is_reachable`.
    pub(super) fn new(whole: A, is_reachable: &[bool]) -> Parts<A, T> {
        Parts {
            trimmer: Trimmer::new(whole, is_reachable),
            segments: FxHashMap::default(),
            sizes: FxHashMap::default(),
            reached: SparseSet::new(),
        }
    }

    /// The automaton with all segments.
    pub(super) fn whole(&self) -> &A {
        &self.trimmer.whole
    }

    /// The sources of the transitions into each state of the whole automaton.
    pub(super) fn predecessors(&self) -> &Predecessors {
        &self.trimmer.predecessors
    }

    /// The segment between two ends, or nothing if no run leads from one to the other.
    pub(super) fn between(
        &mut self,
        ends: Ends,
        store: &mut T,
    ) -> Option<NoodleSegment<T::Stored>> {
        self.segments
            .entry(ends.last)
            .or_insert_with(|| build_segments(&mut self.trimmer, ends, store))
            .get(&ends.initial)
            .cloned()
    }

    /// The number of states of the segment between two ends, which is one if it has no words.
    pub(super) fn size(&mut self, ends: Ends, store: &mut T) -> usize {
        let Some(NoodleSegment { automaton, initial }) = self.between(ends, store) else {
            return 1;
        };

        *self.sizes.entry((ends.last, initial)).or_insert_with(|| {
            reach(&mut self.reached, automaton.automaton(), initial);
            self.reached.len()
        })
    }
}

/// The parts of `segments` between all their ends, of which the noodles of a segment automaton consist.
///
/// A single segment counts as the first one. If no run leads from one end to the other, the part is left out, unless
/// `keeps_empty` asks for a segment without words.
#[must_use]
pub fn segment_parts<A: SegmentAutomaton, T: SegmentStore<A>>(
    segments: &[&A],
    keeps_empty: bool,
    store: &mut T,
) -> Vec<SegmentPart<T::Stored>> {
    let mut empty = None;
    let mut found = Vec::new();

    for (index, &segment) in segments.iter().enumerate() {
        let is_last = index > 0 && index + 1 == segments.len();
        let states = |states: &SparseSet| states.iter().copied().map(Some).collect::<Vec<_>>();
        let all_states = || vec![None];

        let initials = if index == 0 {
            all_states()
        } else {
            states(&segment.automaton().initial)
        };

        let lasts = if is_last {
            all_states()
        } else {
            states(&segment.automaton().finals)
        };

        let automaton = segment.automaton();
        let is_reachable = automaton.reachable_marks(&automaton.initial);
        let mut parts = Parts::new(segment.clone(), &is_reachable);

        for last in lasts {
            for &initial in &initials {
                let ends = Ends { initial, last };

                let segment = match parts.between(ends, store) {
                    None if keeps_empty => empty
                        .get_or_insert_with(|| without_words(segment, store))
                        .clone(),
                    None => continue,
                    Some(segment) => segment,
                };

                found.push(SegmentPart { ends, segment });
            }
        }
    }

    found
}

/// Puts the states that runs from `start` reach into `reached`.
pub(super) fn reach<K: Key>(reached: &mut SparseSet, automaton: &Automaton<K>, start: State) {
    reached.clear();
    reached.insert(start);
    let mut num_done = 0;

    while let Some(&state) = reached.get(num_done) {
        num_done += 1;
        reached.extend(automaton.delta[state].successors());
    }
}

/// The segments that end where the one between `ends` does, by the state where noodles enter them.
fn build_segments<A: SegmentAutomaton, T: SegmentStore<A>>(
    trimmer: &mut Trimmer<A>,
    ends: Ends,
    store: &mut T,
) -> SegmentsByInitial<T::Stored> {
    let Some(mut part) = trimmer.trim(ends.last) else {
        return FxHashMap::default();
    };

    if ends.initial.is_none() {
        // An automaton that is not cut is not worth a reduction, as it stays the same for all noodles.
        if ends.last.is_some() {
            (part, _) = part.reduced();
        }

        part.unify_initial();
        let initial = part.automaton().initial.first().copied();
        let automaton = store.store(part);
        let segment = initial.map(|initial| NoodleSegment { automaton, initial });

        return segment.map(|segment| (None, segment)).into_iter().collect();
    }

    // The reduction keeps the language of every state, so the segments of all initial states can share its result.
    let (reduced, classes) = part.reduced();
    let automaton = store.store(reduced);

    let segments = part.automaton().initial.iter().filter_map(|&state| {
        let automaton = automaton.clone();
        let segment = NoodleSegment {
            automaton,
            initial: classes.get(state)?,
        };

        Some((Some(trimmer.kept[state]), segment))
    });

    segments.collect()
}

/// A segment of `whole` that accepts nothing.
pub(super) fn without_words<A: SegmentAutomaton, T: SegmentStore<A>>(
    whole: &A,
    store: &mut T,
) -> NoodleSegment<T::Stored> {
    let mut automaton = Automaton::new();
    let initial = automaton.add_state();
    automaton.initial.insert(initial);

    NoodleSegment {
        automaton: store.store(whole.with_part(automaton, [])),
        initial,
    }
}
