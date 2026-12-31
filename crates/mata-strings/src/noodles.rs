//! Noodles, with which a string solver splits an equation into simpler ones.
//!
//! ```
//! use mata_strings::noodles::{DelimiterOrder, LEFT_DELIMITER, NoodleOptions, equation_product, noodles};
//!
//! // The equation xy = z, where x and y are any words over a and b, and z is in a*b*.
//! let [x, y] = [mata_regex::parse("[ab]*")?, mata_regex::parse("[ab]*")?];
//! let z = mata_regex::parse("a*b*")?;
//! let product = equation_product([&x, &y], [&z], DelimiterOrder::Any, &[]).expect("there are solutions");
//!
//! let mut cases = Vec::new();
//! for noodle in noodles(&product, LEFT_DELIMITER, NoodleOptions::default()) {
//!     let [x, y] = [&noodle[0], &noodle[1]].map(|segment| segment.to_automaton().minimize());
//!     cases.push([mata_regex::to_string(&x)?, mata_regex::to_string(&y)?]);
//! }
//!
//! // Either x has no b, or y has no a. In both cases, every x goes with every y.
//! assert_eq!(cases, [["a*", "a*b*"], ["a*b+", "b*"]]);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! A *segment automaton* is a chain of automata, its *segments*. Transitions under *delimiters* lead from each segment
//! to the next one, and there are no others under these symbols. The initial states are in the first segment and the
//! final ones in the last.
//!
//! A *noodle* is what is left of a segment automaton after the choice of one transition between each two neighbours. It
//! has one automaton for every segment, which accepts the words between the ends of two chosen transitions. All noodles
//! together accept the same words as the segment automaton, and the segments of one noodle can be solved apart from each
//! other.
//!
//! [`equation_product`] makes the segment automaton of an equation. With a single automaton on the right side, only the
//! left side has delimiters. Then [`noodles`] is enough, and segment `i` of a noodle has the words for automaton `i` of
//! the left side. With more automata there, [`counted_noodles`] tells to which ones a segment belongs.
//!
//! A variable that stands on a side twice is in the list of the side twice. The solver has to intersect the words of
//! its two segments.

mod equation;
mod segment;
mod transducer;

use std::cell::OnceCell;
use std::cmp::Reverse;
use std::hash::Hash;
use std::iter::{self, FusedIterator};
use std::ops::Deref;
use std::sync::Arc;
use std::{fmt, mem, vec};

use indexmap::IndexMap;
use mata_core::nfa::{Direction, Epsilon, InclusionOptions, Predecessors};
use mata_core::nft::{Composition, CompositionError, JumpMode};
use mata_core::{
    Automaton, Interval, IntervalNfa, IntervalNft, Key, Level, Limits, Nfa, Nft, Renaming,
    SparseSet, State, Symbol, Transducer,
};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::SliceRandom;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use segment::{Parts, reach, without_words};
use transducer::{project, reduced};

#[doc(hidden)]
pub use equation::left_side_product;
pub use equation::{DelimiterOrder, LEFT_DELIMITER, RIGHT_DELIMITER, equation_product};
#[doc(hidden)]
pub use segment::{Ends, SegmentPart, segment_parts};
pub use segment::{NoodleSegment, SegmentAutomaton, SegmentStore, Segmentation, SharedSegments};
pub use transducer::{
    INPUT_DELIMITER, OUTPUT_DELIMITER, PlacedSegment, ProjectionCache, TransducerNoodles,
    TransducerProductError, TransducerProductOptions, TransducerSegment, transducer_noodles,
    transducer_product,
};
#[doc(hidden)]
pub use transducer::{minimal_if_smaller, reads_in_one_state};

/// The order in which noodles come.
///
/// The search goes from the first segment to the last one, and for every segment it chooses among the pairs of an
/// initial and a final state. The order says which pair comes first. So the first noodle has the best choice for its
/// first segment, but it need not be the best one as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NoodleOrder {
    /// The order in which the segment automaton has the states. This is the default.
    #[default]
    Forward,
    /// The opposite of [`Forward`](NoodleOrder::Forward).
    Reverse,
    /// Pairs whose segment has fewer states come first, and those with the same number are in the forward order.
    ///
    /// This builds the segments of all pairs when the search first looks at them.
    SmallestFirst,
    /// Pairs whose segment has more states come first, and those with the same number are in the forward order.
    LargestFirst,
    /// The pairs are shuffled.
    Random {
        /// The start of the random numbers. The same seed gives the same order, but maybe another one in a later
        /// version of this crate.
        seed: u64,
    },
}

/// Which noodles there are and in which order they come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NoodleOptions {
    /// The order of the noodles.
    pub order: NoodleOrder,
    /// Whether noodles may have segments that accept nothing. Off by default.
    pub keeps_empty: bool,
}

/// A segment of a noodle with the position where it starts.
#[derive(Clone, Copy, Debug)]
pub struct CountedSegment<'a, P> {
    /// The segment.
    pub segment: &'a NoodleSegment<P>,
    /// How often a run reads each of the delimiters before the segment. The delimiter with the lowest number is first.
    pub counts: &'a [u32],
}

/// A noodle that borrows from the search. It is gone at the next step.
#[derive(Clone, Copy, Debug)]
pub struct Noodle<'a, P> {
    segments: &'a [NoodleSegment<P>],
    /// The ends of each segment.
    ends: &'a [Ends],
    segmentation: &'a Segmentation,
}

impl<'a, P> Noodle<'a, P> {
    /// The segments that are not left out.
    #[must_use]
    pub fn segments(&self) -> &'a [NoodleSegment<P>] {
        self.segments
    }

    /// These segments with their positions.
    pub fn counted(&self) -> impl ExactSizeIterator<Item = CountedSegment<'a, P>> + use<'a, P> {
        let segmentation = self.segmentation;
        let segments = self.segments.iter().zip(self.ends);

        segments.map(|(segment, ends)| CountedSegment {
            segment,
            counts: segmentation.counts_or_zeros(ends.initial),
        })
    }
}

/// What happens to segments that accept only the empty word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmptyWords {
    Kept,
    LeftOut,
}

/// A segment for which the search chooses the ends.
struct SearchLevel {
    /// The choices that are left.
    choices: vec::IntoIter<Ends>,
    /// How many of the segments before it are not left out.
    num_before: usize,
}

/// Finds the ends between which noodles pass through one segment after the other.
///
/// Without segments that accept nothing, every way that starts can be completed.
struct Choices {
    /// Whether noodles may have segments without words.
    keeps_empty: bool,
    /// For every segment the states where noodles can leave it.
    lasts: Vec<Vec<Option<State>>>,
    /// For the number of a segment and a state where noodles enter it, the states where they can leave it.
    lasts_from: FxHashMap<(usize, State), Vec<Option<State>>>,
    /// The states where noodles enter the segment whose choices were found last.
    entered: SparseSet,
    /// The states that the last search found.
    reached: SparseSet,
}

impl Choices {
    /// Goes back from the final states of `segments`, the automaton without the transitions between segments.
    fn new<K: Key>(
        segments: &Automaton<K>,
        predecessors: &Predecessors,
        segmentation: &Segmentation,
        keeps_empty: bool,
    ) -> Choices {
        let mut is_useful = vec![keeps_empty; segments.num_states()];
        let mut stack = segments.finals.to_vec();
        let mut lasts = vec![vec![None]];

        for cuts in segmentation.cuts().iter().rev() {
            // From the ends of the segment after the cut to all of its states that lead there.
            while let Some(state) = stack.pop() {
                if !mem::replace(&mut is_useful[state], true) {
                    stack.extend(predecessors.of(state));
                }
            }

            let useful = cuts.iter().filter(|cut| is_useful[cut.target]);
            let mut sources = useful.map(|cut| cut.source).collect::<Vec<_>>();
            // The transitions of a state come one after the other.
            sources.dedup();

            stack.extend(&sources);
            lasts.push(sources.into_iter().map(Some).collect());
        }

        lasts.reverse();

        Choices {
            keeps_empty,
            lasts,
            lasts_from: FxHashMap::default(),
            entered: SparseSet::new(),
            reached: SparseSet::new(),
        }
    }

    /// The ends of the segment number `index` for noodles that leave the one before in `last`, or all of the first one.
    fn after<K: Key>(
        &mut self,
        index: usize,
        last: Option<State>,
        segments: &Automaton<K>,
        segmentation: &Segmentation,
    ) -> Vec<Ends> {
        let lasts = &self.lasts[index];

        let Some(last) = last else {
            let ends = lasts.iter().map(|&last| Ends {
                initial: None,
                last,
            });

            return ends.collect();
        };

        let cuts = segmentation.cuts_from(last).iter();
        self.entered.clear();
        self.entered.extend(cuts.map(|cut| cut.target));

        let mut choices = Vec::new();

        for &initial in &self.entered {
            let lasts = if self.keeps_empty || index + 1 == self.lasts.len() {
                lasts
            } else {
                self.lasts_from.entry((index, initial)).or_insert_with(|| {
                    reach(&mut self.reached, segments, initial);
                    let is_reached = |last: &&Option<State>| {
                        last.is_some_and(|last| self.reached.contains(last))
                    };

                    lasts.iter().filter(is_reached).copied().collect()
                })
            };

            let initial = Some(initial);
            choices.extend(lasts.iter().map(|&last| Ends { initial, last }));
        }

        choices
    }
}

/// The noodles of a segment automaton, which [`noodles`] returns.
///
/// This is a depth-first search that chooses the ends of one segment after the other. Two transitions from one state to
/// another count as one, although their delimiters differ. So two noodles can have the same segments only if others are
/// left out, and just those noodles are remembered to skip the later one.
pub struct Noodles<A: SegmentAutomaton = Nfa, T: SegmentStore<A> = SharedSegments> {
    segmentation: Segmentation,
    parts: Parts<A, T>,
    store: T,
    choices: Choices,
    options: NoodleOptions,
    /// Shuffles the choices if their order is a random one.
    rng: Option<Xoshiro256PlusPlus>,
    empty_words: EmptyWords,
    /// The segments on the way to the current one, and that one.
    levels: Vec<SearchLevel>,
    /// The chosen segments that are not left out.
    segments: Vec<NoodleSegment<T::Stored>>,
    /// The ends of each of them, which tell noodles from each other, since no two segments end in the same state.
    ends: Vec<Ends>,
    /// The ends of the noodles without some of their segments.
    seen: FxHashSet<Box<[Ends]>>,
    /// The segment without words.
    empty: Option<NoodleSegment<T::Stored>>,
}

impl<A: SegmentAutomaton, T: SegmentStore<A>> Noodles<A, T> {
    /// The noodles that [`noodles`] returns, with their automata in `store`.
    #[must_use]
    pub fn with_store(
        automaton: &A,
        delimiter: impl Into<Symbol>,
        options: NoodleOptions,
        store: T,
    ) -> Noodles<A, T> {
        let segmentation = Segmentation::new(automaton.automaton(), [delimiter]);
        Noodles::new(automaton, segmentation, EmptyWords::Kept, options, store)
    }

    /// The noodles that [`counted_noodles`] returns, with their automata in `store`.
    #[must_use]
    pub fn counted_with_store(
        automaton: &A,
        delimiters: impl IntoIterator<Item: Into<Symbol>>,
        options: NoodleOptions,
        store: T,
    ) -> Noodles<A, T> {
        let segmentation = Segmentation::new(automaton.automaton(), delimiters);
        Noodles::new(automaton, segmentation, EmptyWords::LeftOut, options, store)
    }

    fn new(
        whole: &A,
        segmentation: Segmentation,
        empty_words: EmptyWords,
        options: NoodleOptions,
        store: T,
    ) -> Noodles<A, T> {
        let mut segments = whole.automaton().clone();

        for cut in segmentation.cuts().iter().flatten() {
            segments.delta.post_mut(cut.source).take(cut.symbol);
            segments.initial.insert(cut.target);
        }

        let segments = whole.with_part(segments, whole.automaton().states());
        let parts = Parts::new(segments, segmentation.reachable_marks());
        let choices = Choices::new(
            parts.whole().automaton(),
            parts.predecessors(),
            &segmentation,
            options.keeps_empty,
        );

        let rng = match options.order {
            NoodleOrder::Random { seed } => Some(Xoshiro256PlusPlus::seed_from_u64(seed)),
            _ => None,
        };

        let mut noodles = Noodles {
            segmentation,
            parts,
            store,
            choices,
            options,
            rng,
            empty_words,
            levels: Vec::new(),
            segments: Vec::new(),
            ends: Vec::new(),
            seen: FxHashSet::default(),
            empty: None,
        };

        noodles.enter(None);

        noodles
    }

    /// The number of segments of the automaton.
    #[must_use]
    pub fn num_segments(&self) -> usize {
        self.segmentation.num_segments()
    }

    /// The next noodle, which borrows from the search. This saves a copy of its segments.
    pub fn next_noodle(&mut self) -> Option<Noodle<'_, T::Stored>> {
        while let Some(level) = self.levels.last_mut() {
            let Some(ends) = level.choices.next() else {
                self.levels.pop();
                continue;
            };

            // Without the segments that were chosen on other ways.
            self.segments.truncate(level.num_before);
            self.ends.truncate(level.num_before);

            let segment = match self.parts.between(ends, &mut self.store) {
                None if self.options.keeps_empty => self
                    .empty
                    .get_or_insert_with(|| without_words(self.parts.whole(), &mut self.store))
                    .clone(),
                None => continue,
                Some(segment) => segment,
            };

            if !self.is_left_out(&segment) {
                self.segments.push(segment);
                self.ends.push(ends);
            }

            if self.levels.len() < self.num_segments() {
                self.enter(ends.last);
            } else if self.is_new() {
                return Some(Noodle {
                    segments: &self.segments,
                    ends: &self.ends,
                    segmentation: &self.segmentation,
                });
            }
        }

        None
    }

    /// Whether noodles do not have `segment`. The only segment of an automaton always stays.
    fn is_left_out(&self, segment: &NoodleSegment<T::Stored>) -> bool {
        self.empty_words == EmptyWords::LeftOut
            && self.num_segments() > 1
            && segment.accepts_only_empty_word()
    }

    /// Remembers the chosen noodle if another one can have the same segments, and says whether it is new.
    fn is_new(&mut self) -> bool {
        self.segments.len() == self.num_segments()
            || !self.seen.contains(&*self.ends) && self.seen.insert(self.ends.as_slice().into())
    }

    /// Finds the choices for the next segment after the final state `last`, or for the first segment.
    fn enter(&mut self, last: Option<State>) {
        let index = self.levels.len();
        let segments = self.parts.whole().automaton();
        let mut choices = self
            .choices
            .after(index, last, segments, &self.segmentation);

        match self.options.order {
            NoodleOrder::Forward | NoodleOrder::Random { .. } => {}
            NoodleOrder::Reverse => choices.reverse(),
            NoodleOrder::SmallestFirst => {
                choices.sort_by_cached_key(|&ends| self.parts.size(ends, &mut self.store));
            }
            NoodleOrder::LargestFirst => {
                choices.sort_by_cached_key(|&ends| Reverse(self.parts.size(ends, &mut self.store)));
            }
        }

        if let Some(rng) = &mut self.rng {
            choices.shuffle(rng);
        }

        self.levels.push(SearchLevel {
            choices: choices.into_iter(),
            num_before: self.segments.len(),
        });
    }
}

impl<A: SegmentAutomaton, T: SegmentStore<A>> Iterator for Noodles<A, T> {
    type Item = Vec<NoodleSegment<T::Stored>>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_noodle().map(|noodle| noodle.segments().to_vec())
    }
}

impl<A: SegmentAutomaton, T: SegmentStore<A>> FusedIterator for Noodles<A, T> {}

impl<A: SegmentAutomaton, T: SegmentStore<A>> fmt::Debug for Noodles<A, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Noodles").finish_non_exhaustive()
    }
}

/// The keys of the automata and transducers that have noodles, which are symbols and intervals.
pub trait NoodleKey: Key {
    /// The automaton reduced by simulation, with the new numbers of its states.
    #[doc(hidden)]
    #[must_use]
    fn reduce_by_simulation(
        automaton: &Automaton<Self>,
        direction: Direction,
    ) -> (Automaton<Self>, Renaming);

    /// The transducer reduced by simulation, with the new numbers of its states.
    #[doc(hidden)]
    #[must_use]
    fn reduce_transducer(nft: &Transducer<Self>) -> (Transducer<Self>, Renaming);

    /// How the jumps of `nft` are read, which cannot be composed if it has any in the mode without jumps.
    #[doc(hidden)]
    #[must_use]
    fn jump_mode(nft: &Transducer<Self>) -> JumpMode;

    /// The composition on one level of each transducer.
    ///
    /// # Errors
    ///
    /// A [`CompositionError`] if the levels do not fit, or if there are jumps in the mode without them.
    #[doc(hidden)]
    fn compose(
        left: &Transducer<Self>,
        right: &Transducer<Self>,
        composition: Composition<'_>,
        mode: JumpMode,
    ) -> Result<Transducer<Self>, CompositionError>;

    /// The words on one tape of a transducer with two, as a reduced automaton that reads a symbol in every transition.
    #[doc(hidden)]
    #[must_use]
    fn words_on(nft: &Transducer<Self>, tape: Level) -> Automaton<Self>;
}

impl NoodleKey for Symbol {
    fn reduce_by_simulation(nfa: &Nfa, direction: Direction) -> (Nfa, Renaming) {
        nfa.reduce_by_simulation(direction)
    }

    fn reduce_transducer(nft: &Nft) -> (Nft, Renaming) {
        nft.reduce_by_simulation()
    }

    fn jump_mode(_: &Nft) -> JumpMode {
        JumpMode::NoJump
    }

    fn compose(
        left: &Nft,
        right: &Nft,
        composition: Composition<'_>,
        mode: JumpMode,
    ) -> Result<Nft, CompositionError> {
        left.read_as(mode)
            .compose_on_level(right, composition, &Limits::NONE)
    }

    fn words_on(nft: &Nft, tape: Level) -> Nfa {
        let projection = nft.project_to([tape]);
        let (mut words, _) = projection.expect("the tape exists").into_parts();
        words.remove_epsilon(Symbol::EPSILON);

        // The simulation takes longer and hardly ever merges more states here.
        words.reduce_by_bisimulation().0
    }
}

impl NoodleKey for Interval {
    fn reduce_by_simulation(nfa: &IntervalNfa, direction: Direction) -> (IntervalNfa, Renaming) {
        nfa.reduce_by_simulation(direction)
    }

    fn reduce_transducer(nft: &IntervalNft) -> (IntervalNft, Renaming) {
        nft.reduce_by_simulation()
    }

    fn jump_mode(nft: &IntervalNft) -> JumpMode {
        if nft.has_jumps() {
            JumpMode::RepeatSymbol
        } else {
            JumpMode::NoJump
        }
    }

    fn compose(
        left: &IntervalNft,
        right: &IntervalNft,
        composition: Composition<'_>,
        mode: JumpMode,
    ) -> Result<IntervalNft, CompositionError> {
        left.read_as(mode)
            .compose_in_any_way(right, composition, &Limits::NONE)
    }

    fn words_on(nft: &IntervalNft, tape: Level) -> IntervalNfa {
        reduced(project(nft, tape))
    }
}

/// The noodles of a segment automaton with one delimiter, each with a segment for every segment of the automaton.
///
/// The automata of the segments are built when a noodle needs them, so it costs little to stop early.
///
/// ```
/// use mata_strings::noodles::{NoodleOptions, noodles};
/// use mata_core::{Nfa, Symbol};
///
/// // Two ways lead over the delimiter, one after a and the other one after b.
/// let [start, after_a, after_b, end] = [0, 1, 2, 3];
/// let [a, b] = ['a', 'b'].map(Symbol::from);
/// let mut nfa = Nfa::new();
/// nfa.initial.insert(start);
/// nfa.finals.insert(end);
/// nfa.delta.insert(start, a, after_a);
/// nfa.delta.insert(start, b, after_b);
/// nfa.delta.insert(after_a, Symbol::EPSILON, end);
/// nfa.delta.insert(after_b, Symbol::EPSILON, end);
/// nfa.delta.insert(end, 'c', end);
///
/// let first_words = noodles(&nfa, Symbol::EPSILON, NoodleOptions::default())
///     .map(|noodle| noodle[0].to_automaton().shortest_words().collect::<Vec<_>>());
/// assert!(first_words.eq([[[a]], [[b]]]));
/// ```
#[must_use]
pub fn noodles<K: NoodleKey>(
    automaton: &Automaton<K>,
    delimiter: impl Into<Symbol>,
    options: NoodleOptions,
) -> Noodles<Automaton<K>> {
    Noodles::with_store(automaton, delimiter, options, SharedSegments)
}

/// A [`CountedSegment`] that does not borrow from the search.
#[derive(Clone, Debug)]
pub struct OwnedCountedSegment<P = Arc<Nfa>> {
    /// The segment.
    pub segment: NoodleSegment<P>,
    /// How often a run reads each of the delimiters before the segment. The delimiter with the lowest number is first.
    pub counts: Vec<u32>,
}

/// The noodles of a segment automaton with several delimiters, without segments that accept only the empty word.
///
/// Each segment comes with the number of times that each delimiter is read before it. These
/// [`counts`](OwnedCountedSegment::counts) are sorted by the numbers of the delimiters, whatever their order in
/// `delimiters` is. For the product of an equation, `counts[0]` is the place of the segment on the right side, and
/// `counts[1]` is the place on the left side.
///
/// An automaton without transitions under delimiters is a noodle with one segment, whatever its words are.
///
/// No noodle comes twice. To this end, the iterator remembers all those without some of their segments.
///
/// ```
/// use mata_strings::noodles::{NoodleOptions, counted_noodles};
/// use mata_core::Nfa;
///
/// let delimiters = [1000_u32, 1001];
/// let mut nfa = Nfa::new();
/// nfa.delta.insert(0, delimiters[0], 1);
/// nfa.delta.insert(1, delimiters[1], 2);
/// nfa.delta.insert(2, 'a', 2);
/// nfa.initial.insert(0);
/// nfa.finals.insert(2);
///
/// let mut noodles = counted_noodles(&nfa, delimiters, NoodleOptions::default());
/// let noodle = noodles.next().unwrap();
/// assert_eq!(noodle.len(), 1);
/// assert_eq!(noodle[0].counts, [1, 1]);
/// assert!(noodles.next().is_none());
/// ```
pub fn counted_noodles<K: NoodleKey, D: IntoIterator<Item: Into<Symbol>>>(
    automaton: &Automaton<K>,
    delimiters: D,
    options: NoodleOptions,
) -> impl Iterator<Item = Vec<OwnedCountedSegment<Arc<Automaton<K>>>>> + use<K, D> {
    let mut noodles = Noodles::counted_with_store(automaton, delimiters, options, SharedSegments);

    iter::from_fn(move || {
        let noodle = noodles.next_noodle()?;

        let segments = noodle.counted().map(|counted| OwnedCountedSegment {
            segment: counted.segment.clone(),
            counts: counted.counts.to_vec(),
        });

        Some(segments.collect())
    })
}

/// A segment, by its position among the different segments of some noodles.
type SegmentNumber = usize;

/// The different segments of some noodles and what is known about their languages.
struct SegmentLanguages<'a, K: Key, P: Deref<Target = Automaton<K>>> {
    /// Each segment with an automaton without [`EPSILON`](Symbol::EPSILON), which the first comparison builds.
    languages: IndexMap<&'a NoodleSegment<P>, OnceCell<Automaton<K>>, FxBuildHasher>,
    inclusions: FxHashMap<(SegmentNumber, SegmentNumber), bool>,
}

impl<'a, K: NoodleKey, P: Deref<Target = Automaton<K>>> SegmentLanguages<'a, K, P> {
    fn new() -> SegmentLanguages<'a, K, P> {
        SegmentLanguages {
            languages: IndexMap::default(),
            inclusions: FxHashMap::default(),
        }
    }

    fn number(&mut self, segment: &'a NoodleSegment<P>) -> SegmentNumber {
        let entry = self.languages.entry(segment);
        let number = entry.index();
        entry.or_default();

        number
    }

    fn is_included(&mut self, smaller: SegmentNumber, bigger: SegmentNumber) -> bool {
        if smaller == bigger {
            return true;
        }

        let language = |number: SegmentNumber| {
            let segment = self.languages.get_index(number);
            let (segment, language) = segment.expect("every number has a segment");

            language.get_or_init(|| {
                let mut language = segment.to_automaton();
                language.remove_epsilon(Symbol::EPSILON);

                language
            })
        };

        *self.inclusions.entry((smaller, bigger)).or_insert_with(|| {
            language(smaller).is_included_in_with(
                language(bigger),
                InclusionOptions {
                    epsilon: Epsilon::Symbol,
                    ..InclusionOptions::default()
                },
            )
        })
    }

    /// The noodles whose segment is not included in that of another one that stays.
    fn keep_largest(
        &mut self,
        noodles: Vec<usize>,
        segment_of: impl Fn(usize) -> SegmentNumber,
    ) -> Vec<usize> {
        let mut kept = Vec::<usize>::new();

        for noodle in noodles {
            let segment = segment_of(noodle);

            if kept
                .iter()
                .any(|&other| self.is_included(segment, segment_of(other)))
            {
                continue;
            }

            kept.retain(|&other| !self.is_included(segment_of(other), segment));
            kept.push(noodle);
        }

        kept
    }
}

/// Leaves out noodles of which another noodle accepts all words, and returns the numbers of the others.
///
/// A noodle goes if there is another one with the same counts and the same segments, except for one segment with a
/// language that includes that of its counterpart. This is repeated for one position after the other. So the remaining
/// noodles accept the same tuples of words as all of them together.
///
/// Segments are the same here if they are equal, so they have to share an automaton. In the languages,
/// [`EPSILON`](Symbol::EPSILON) reads nothing.
///
/// The noodles with the same counts come one after the other in the result.
#[must_use]
pub fn merge_noodles<K: NoodleKey, P: Deref<Target = Automaton<K>>>(
    noodles: &[Vec<OwnedCountedSegment<P>>],
) -> Vec<usize> {
    let mut segments = SegmentLanguages::new();

    let numbers = noodles
        .iter()
        .map(|noodle| {
            let numbers = noodle
                .iter()
                .map(|counted| segments.number(&counted.segment));

            numbers.collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let counts = |noodle: usize| {
        let counts = noodles[noodle].iter().map(|counted| &*counted.counts);
        counts.collect::<Vec<_>>()
    };

    let mut kept = Vec::new();

    for mut noodles in grouped(0..noodles.len(), counts) {
        for position in 0..numbers[noodles[0]].len() {
            let others = |noodle: usize| {
                let numbers = &numbers[noodle];
                (&numbers[..position], &numbers[position + 1..])
            };

            noodles = grouped(noodles, others)
                .flat_map(|noodles| {
                    segments.keep_largest(noodles, |noodle| numbers[noodle][position])
                })
                .collect();
        }

        kept.extend(noodles);
    }

    kept
}

/// Puts items with equal keys together. The groups and the items in them stay in the order in which they come first.
fn grouped<K: Eq + Hash>(
    items: impl IntoIterator<Item = usize>,
    key: impl Fn(usize) -> K,
) -> impl Iterator<Item = Vec<usize>> {
    let mut groups = IndexMap::<K, Vec<usize>, FxBuildHasher>::default();

    for item in items {
        groups.entry(key(item)).or_default().push(item);
    }

    groups.into_values()
}

#[cfg(test)]
mod tests {
    use mata_core::delta::Entry;

    use super::*;

    #[test]
    fn delimiter_without_targets() {
        let state = State::from(0);
        let mut nfa = Nfa::new();
        nfa.initial.insert(state);
        nfa.finals.insert(state);
        let empty = Entry::new(Symbol::EPSILON);
        nfa.delta.post_mut(state).insert_at(0, empty);

        for order in [NoodleOrder::Forward, NoodleOrder::SmallestFirst] {
            for keeps_empty in [false, true] {
                let options = NoodleOptions { order, keeps_empty };
                let mut noodles = noodles(&nfa, Symbol::EPSILON, options);
                assert_eq!(noodles.num_segments(), 2);
                assert!(noodles.next().is_none());

                let mut noodles = counted_noodles(&nfa, [Symbol::EPSILON], options);
                assert!(noodles.next().is_none());
            }
        }
    }
}
