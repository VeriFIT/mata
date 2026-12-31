//! The noodles of a transducer between two concatenations, and the words on the tapes of its segments.
//!
//! The transducer is composed with the concatenation of the inputs and then with that of the outputs. The delimiters of
//! one side are read while the other side waits. The result is a segment automaton with two delimiters, whose noodles
//! are found like those of an equation. A segment is a transducer itself, and the words on each of its tapes are made
//! into a small automaton.

use std::ops::ControlFlow;
use std::sync::{Arc, Weak};
use std::{fmt, slice};

use lru::LruCache;
use mata_core::delta::{Entry, IntervalPostBuilder, Post, StateUnion};
use mata_core::nft::{Composition, CompositionError, CompositionNormalization, JumpMode};
use mata_core::{
    Automaton, Delta, Interval, IntervalNfa, IntervalNft, Key, Level, LevelError, State, Symbol,
    Transducer, Transition,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use thiserror::Error;

use super::equation::concatenate;
use super::{NoodleKey, NoodleOptions, NoodleOrder, NoodleSegment, Noodles, SharedSegments};

/// The delimiter between the automata for the input of a transducer.
pub const INPUT_DELIMITER: Symbol = Symbol::new(u32::MAX - 2);

/// The delimiter between the automata for the output of a transducer.
pub const OUTPUT_DELIMITER: Symbol = Symbol::new(u32::MAX - 3);

/// The input of a transducer, its first tape.
const INPUT: Level = Level::ZERO;

/// The output of a transducer, its second tape.
const OUTPUT: Level = Level::new(1);

/// How a transducer is combined with the automata for its tapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TransducerProductOptions {
    /// Whether transitions that read nothing are removed and the result is reduced by simulation. Off by default.
    pub reduces_segments: bool,
    /// Whether the transducer is composed with one input automaton after the other if this gives the same relation.
    ///
    /// This is so if it relates the concatenation of two words to the concatenations of what it relates them to. This
    /// is recognized only for transducers with a single initial and final state in which all symbols are read. Off by
    /// default.
    pub splits_input: bool,
}

/// Error of the noodles of a transducer.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum TransducerProductError {
    /// The transducer has no input and output, or more tapes than these.
    #[error("noodles need a transducer with 2 levels, but there are {num_levels}")]
    NumLevels {
        /// The number of levels.
        num_levels: usize,
    },
    /// The transducer cannot be composed with the automata, for example because it reads symbols and has jumps.
    #[error(transparent)]
    Composition(#[from] CompositionError),
    /// Transducers do not fit together.
    #[error(transparent)]
    Level(#[from] LevelError),
}

/// A segment of a noodle of a transducer.
#[derive(Clone, Debug)]
pub struct TransducerSegment<K: Key = Symbol> {
    /// The part of the transducer.
    pub transducer: Transducer<K>,
    /// The words that the transducer reads.
    pub input: Automaton<K>,
    /// The words that it writes.
    pub output: Automaton<K>,
}

impl<K: NoodleKey> TransducerSegment<K> {
    /// The segment with this part of a transducer.
    ///
    /// # Errors
    ///
    /// A [`TransducerProductError`] if `transducer` does not have two levels.
    pub fn new(transducer: Transducer<K>) -> Result<TransducerSegment<K>, TransducerProductError> {
        TransducerSegment::with_words(transducer, K::words_on)
    }

    /// The segment with this part of a transducer, where `words_on` finds the words on a tape.
    fn with_words(
        transducer: Transducer<K>,
        mut words_on: impl FnMut(&Transducer<K>, Level) -> Automaton<K>,
    ) -> Result<TransducerSegment<K>, TransducerProductError> {
        check_tapes(&transducer)?;

        Ok(TransducerSegment {
            input: words_on(&transducer, INPUT),
            output: words_on(&transducer, OUTPUT),
            transducer,
        })
    }
}

/// A segment of a noodle of a transducer with the two automata to which it belongs.
#[derive(Clone, Debug)]
pub struct PlacedSegment<K: Key = Symbol> {
    /// The segment, which other noodles may share.
    pub segment: Arc<TransducerSegment<K>>,
    /// The number of the input automaton.
    pub input: u32,
    /// The number of the output automaton.
    pub output: u32,
}

type SharedParts<K> = FxHashMap<NoodleSegment<Arc<Transducer<K>>>, Weak<TransducerSegment<K>>>;

/// The noodles of a transducer, which [`transducer_noodles`] returns.
///
/// The noodles that exist at the same time share their segments.
#[derive(Debug)]
pub struct TransducerNoodles<K: NoodleKey = Symbol> {
    /// There is nothing if there are no noodles at all.
    noodles: Option<Noodles<Transducer<K>>>,
    /// The segments by their part of the product.
    segments: SharedParts<K>,
}

impl<K: NoodleKey> Iterator for TransducerNoodles<K> {
    type Item = Vec<PlacedSegment<K>>;

    fn next(&mut self) -> Option<Self::Item> {
        let noodle = self.noodles.as_mut()?.next_noodle()?;
        let segments = noodle.counted().map(|counted| {
            let known = self.segments.entry(counted.segment.clone()).or_default();

            let segment = known.upgrade().unwrap_or_else(|| {
                let segment = TransducerSegment::new(counted.segment.to_automaton());
                let segment = Arc::new(segment.expect("a part has as many tapes"));
                *known = Arc::downgrade(&segment);

                segment
            });

            // The delimiter of the output is the smaller one.
            let [output, input] = counted.counts else {
                unreachable!("there are two delimiters")
            };

            PlacedSegment {
                segment,
                input: *input,
                output: *output,
            }
        });

        Some(segments.collect())
    }
}

/// The noodles of `nft` between a concatenation of `inputs` and one of `outputs`, in the given order.
///
/// Every segment reads a part of the word of one input automaton and writes a part of the word of one output
/// automaton. There are no noodles without inputs or without outputs.
///
/// Each automaton should have only one initial and one final state, as this leaves fewer noodles.
/// [`unify_initial`](Automaton::unify_initial) and [`unify_final`](Automaton::unify_final) merge them.
///
/// A transducer over intervals may have jumps. A segment then has the jumps that belong to it.
///
/// The transducer and the automata should not read [`INPUT_DELIMITER`], [`OUTPUT_DELIMITER`] or
/// [`DONT_CARE`](Symbol::DONT_CARE), which stands for the delimiters too.
///
/// ```
/// use mata_strings::noodles::{NoodleOrder, TransducerProductOptions, transducer_noodles};
/// use mata_core::{Nfa, Nft};
///
/// // Replaces every a by b.
/// let mut nft = Nft::empty_word(2)?;
/// nft.insert_words(0, [b"a", b"b"], 0)?;
///
/// // The input aa for two outputs with the word b.
/// let [input, output] = ["aa", "b"].map(|word| Nfa::from_word(word.chars()));
/// let options = TransducerProductOptions::default();
/// let mut noodles = transducer_noodles(&nft, [&input], [&output, &output], options, NoodleOrder::default())?;
///
/// let noodle = noodles.next().unwrap();
/// assert!(noodle.iter().map(|part| (part.input, part.output)).eq([(0, 0), (0, 1)]));
/// assert!(noodle[1].segment.input.is_equivalent_to(&Nfa::from_word(b"a")));
/// assert!(noodle[1].segment.output.is_equivalent_to(&output));
/// assert!(noodles.next().is_none());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// A [`TransducerProductError`] if the transducer does not have two levels or if it reads symbols and has jumps.
///
/// # Panics
///
/// If the product of the automata has more than [`MAX_STATES`](State::MAX_STATES) states.
pub fn transducer_noodles<'a, K: NoodleKey>(
    nft: &Transducer<K>,
    inputs: impl IntoIterator<Item = &'a Automaton<K>>,
    outputs: impl IntoIterator<Item = &'a Automaton<K>>,
    options: TransducerProductOptions,
    order: NoodleOrder,
) -> Result<TransducerNoodles<K>, TransducerProductError> {
    let product = transducer_product(nft, inputs, outputs, options)?;
    let delimiters = [OUTPUT_DELIMITER, INPUT_DELIMITER];

    let options = NoodleOptions {
        order,
        keeps_empty: false,
    };

    Ok(TransducerNoodles {
        noodles: product.map(|product| {
            Noodles::counted_with_store(&product, delimiters, options, SharedSegments)
        }),
        segments: FxHashMap::default(),
    })
}

/// The segment automaton whose noodles are those of `nft` between a concatenation of `inputs` and one of `outputs`.
///
/// It reads the input and the output of the transducer in turns. [`INPUT_DELIMITER`] and [`OUTPUT_DELIMITER`] stand
/// where the transducer has read a word of one of the automata and goes on with the next one, and they are read from
/// both tapes in one jump. The result is `None` if there are no inputs or no outputs, or if the transducer does not
/// relate any words of the two concatenations.
///
/// As for [`transducer_noodles`], nothing else should read the delimiters or [`DONT_CARE`](Symbol::DONT_CARE).
///
/// # Errors
///
/// A [`TransducerProductError`] if the transducer does not have two levels or if it reads symbols and has jumps.
///
/// # Panics
///
/// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
pub fn transducer_product<'a, K: NoodleKey>(
    nft: &Transducer<K>,
    inputs: impl IntoIterator<Item = &'a Automaton<K>>,
    outputs: impl IntoIterator<Item = &'a Automaton<K>>,
    options: TransducerProductOptions,
) -> Result<Option<Transducer<K>>, TransducerProductError> {
    check_tapes(nft)?;

    let Some(outputs) = concatenate(outputs, OUTPUT_DELIMITER) else {
        return Ok(None);
    };

    let read = if options.splits_input && reads_in_one_state(nft) {
        read_apart(nft, inputs)?
    } else {
        read_together(nft, inputs)?
    };

    let Some(mut read) = read else {
        return Ok(None);
    };

    read.trim();

    if read.automaton().finals.is_empty() {
        return Ok(None);
    }

    // Each side waits while the other one goes from one automaton to the next.
    let mut outputs = Transducer::from(outputs);
    outputs.insert_rounds(INPUT_DELIMITER.into(), JumpMode::NoJump);
    let mode = K::jump_mode(&read);
    read.insert_rounds(OUTPUT_DELIMITER.into(), mode);
    let composition = on_tape(&[OUTPUT], CompositionNormalization::Trim);
    let mut product = K::compose(&outputs, &read, composition, mode)?;

    if options.reduces_segments && !product.automaton().finals.is_empty() {
        if K::jump_mode(&product) != JumpMode::NoJump {
            product.remove_empty_rounds();
        }

        product.remove_epsilon(Symbol::EPSILON);
        product.trim();
        (product, _) = K::reduce_transducer(&product);
        product.trim();
    }

    if product.automaton().finals.is_empty() {
        return Ok(None);
    }

    join_delimiters(&mut product);

    Ok(Some(product))
}

/// Whether one state is the only initial and the only final one, and no other one reads symbols from the input.
///
/// Such a transducer relates the concatenation of two words to the concatenations of what it relates them to.
#[must_use]
pub fn reads_in_one_state<K: Key>(nft: &Transducer<K>) -> bool {
    let automaton = nft.automaton();

    let (&[start], &[end]) = (&*automaton.initial, &*automaton.finals) else {
        return false;
    };

    let mut others = automaton
        .states()
        .filter(|&state| state != start && nft.levels().level(state) == INPUT);

    start == end
        && others.all(|state| {
            let mut entries = automaton.delta[state].iter();
            entries.all(|entry| entry.key().is_epsilon())
        })
}

/// Everything on which the reduction of a projection depends.
#[derive(PartialEq, Eq, Hash)]
struct Projection {
    num_states: usize,
    /// The initial and the final states in their order, which can decide about the numbers of the new states.
    initial: Box<[State]>,
    finals: Box<[State]>,
    transitions: Box<[Transition<Interval>]>,
}

impl Projection {
    fn size(&self) -> usize {
        self.initial.len() + self.finals.len() + 4 * self.transitions.len()
    }
}

impl From<&IntervalNfa> for Projection {
    fn from(words: &IntervalNfa) -> Projection {
        Projection {
            num_states: words.num_states(),
            initial: words.initial.iter().copied().collect(),
            finals: words.finals.iter().copied().collect(),
            transitions: words.delta.transitions().collect(),
        }
    }
}

/// The reduced words on the tapes of segments, which a solver may meet again and again.
///
/// The cache forgets those that were not needed for the longest time.
///
/// ```
/// use mata_strings::noodles::{ProjectionCache, TransducerSegment};
/// use mata_core::{Interval, IntervalNft};
///
/// let digits = Interval::new('0', '9')?;
/// let letters = Interval::new('a', 'z')?;
/// let mut nft = IntervalNft::empty_word(2)?;
/// nft.insert_words(0, [[digits], [letters]], 0)?;
///
/// let mut cache = ProjectionCache::new();
/// let segment = cache.segment(nft.clone())?;
/// assert_eq!(segment.output.delta.used_keys(), [letters]);
/// assert!(segment.output.is_identical(&TransducerSegment::new(nft)?.output));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct ProjectionCache {
    reductions: LruCache<Projection, IntervalNfa, FxBuildHasher>,
    /// The sum of the sizes of all projections and reductions, in numbers.
    size: usize,
    /// The greatest size.
    capacity: usize,
}

impl ProjectionCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> ProjectionCache {
        ProjectionCache::with_capacity(1 << 23)
    }

    fn with_capacity(capacity: usize) -> ProjectionCache {
        ProjectionCache {
            reductions: LruCache::unbounded_with_hasher(FxBuildHasher),
            size: 0,
            capacity,
        }
    }

    /// The segment with this part of a transducer. The words on its tapes come from the cache if they are in it.
    ///
    /// # Errors
    ///
    /// A [`TransducerProductError`] if `transducer` does not have two levels.
    pub fn segment(
        &mut self,
        transducer: IntervalNft,
    ) -> Result<TransducerSegment<Interval>, TransducerProductError> {
        TransducerSegment::with_words(transducer, |nft, tape| self.words_on(nft, tape))
    }

    fn words_on(&mut self, nft: &IntervalNft, tape: Level) -> IntervalNfa {
        let words = project(nft, tape);
        let projection = Projection::from(&words);

        if let Some(reduction) = self.reductions.get(&projection) {
            return reduction.clone();
        }

        let reduction = reduced(words);
        let size = projection.size() + size_of_reduction(&reduction);

        if size <= self.capacity {
            self.reductions.push(projection, reduction.clone());
            self.size += size;
        }

        while self.size > self.capacity
            && let Some((projection, reduction)) = self.reductions.pop_lru()
        {
            self.size -= projection.size() + size_of_reduction(&reduction);
        }

        reduction
    }
}

impl Default for ProjectionCache {
    fn default() -> ProjectionCache {
        ProjectionCache::new()
    }
}

impl fmt::Debug for ProjectionCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectionCache")
            .field("len", &self.reductions.len())
            .field("size", &self.size)
            .field("capacity", &self.capacity)
            .finish()
    }
}

/// Automata with fewer states are left alone. Their products stay small, and solvers depend on the form of the noodles.
const MIN_STATES: usize = 64;

/// All sets of states of the construction together can have this many times the number of states of the automaton.
const MAX_GROWTH: usize = 8;

/// The minimal deterministic automaton for the language of a large automaton, if it has fewer states and is easy to
/// find.
///
/// The segments of a product have its states, so equivalent states that a simulation cannot merge lead to more noodles.
/// The construction stops as soon as the DFA is not smaller or takes too long.
///
/// ```
/// use mata_strings::noodles::minimal_if_smaller;
/// use mata_core::{Interval, IntervalNfa};
///
/// // A loop through 100 states where one is enough.
/// let digits = Interval::new('0', '9')?;
/// let mut nfa = IntervalNfa::new();
/// for state in 0..100 {
///     nfa.delta.insert(state, digits, (state + 1) % 100);
///     nfa.finals.insert(state);
/// }
/// nfa.initial.insert(0);
///
/// assert_eq!(minimal_if_smaller(&nfa).map(|minimal| minimal.num_states()), Some(1));
/// # Ok::<(), mata_core::IntervalError>(())
/// ```
#[must_use]
pub fn minimal_if_smaller(nfa: &IntervalNfa) -> Option<IntervalNfa> {
    let num_states = nfa.num_states();

    if num_states < MIN_STATES {
        return None;
    }

    let mut dfa = IntervalNfa::new();
    let mut budget = Some(MAX_GROWTH * num_states);

    nfa.to_trimmed()
        .determinize_into(&mut dfa, None, |_, state, macrostate| {
            budget = budget
                .filter(|_| state.index() < num_states)
                .and_then(|budget| budget.checked_sub(macrostate.len()));

            if budget.is_some() {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        });

    budget?;
    dfa.trim();

    dfa.minimize_dfa()
        .ok()
        .map(|(minimal, _)| minimal)
        .filter(|minimal| minimal.num_states() < num_states)
}

/// Fails unless a transducer has an input and an output and nothing else.
fn check_tapes<K: Key>(nft: &Transducer<K>) -> Result<(), TransducerProductError> {
    match nft.levels().num_levels() {
        2 => Ok(()),
        num_levels => Err(TransducerProductError::NumLevels { num_levels }),
    }
}

/// Composes the input of `nft` with all `inputs` at once.
fn read_together<'a, K: NoodleKey>(
    nft: &Transducer<K>,
    inputs: impl IntoIterator<Item = &'a Automaton<K>>,
) -> Result<Option<Transducer<K>>, TransducerProductError> {
    let Some(inputs) = concatenate(inputs, INPUT_DELIMITER) else {
        return Ok(None);
    };

    let mode = K::jump_mode(nft);
    let mut nft = nft.clone();
    nft.insert_rounds(INPUT_DELIMITER.into(), mode);
    let composition = on_tape(&[INPUT], CompositionNormalization::Trim);

    Ok(Some(K::compose(&inputs.into(), &nft, composition, mode)?))
}

/// Composes the input of `nft` with each of the `inputs` and concatenates the results.
fn read_apart<'a, K: NoodleKey>(
    nft: &Transducer<K>,
    inputs: impl IntoIterator<Item = &'a Automaton<K>>,
) -> Result<Option<Transducer<K>>, TransducerProductError> {
    let mode = K::jump_mode(nft);
    let composition = on_tape(&[INPUT], CompositionNormalization::None);
    let mut all: Option<Transducer<K>> = None;

    for input in inputs {
        let read = K::compose(&input.clone().into(), nft, composition, mode)?;

        match &mut all {
            Some(all) => all.append_over(read, INPUT_DELIMITER)?,
            None => all = Some(read),
        }
    }

    Ok(all)
}

/// The composition of an automaton with one tape of a transducer, which keeps the tape.
fn on_tape(tape: &[Level; 1], normalization: CompositionNormalization) -> Composition<'_> {
    Composition {
        keeps_levels: true,
        normalization,
        ..Composition::new(&[Level::ZERO], tape)
    }
}

/// Puts one jump in the place of the two transitions in which the tapes read a delimiter.
fn join_delimiters<K: Key>(nft: &mut Transducer<K>) {
    let delta = &nft.automaton().delta;
    let is_start = |state: State| nft.levels().level(state) == INPUT;
    let mut union = StateUnion::new();
    let mut joined = Vec::new();

    for state in nft.automaton().states().filter(|&state| is_start(state)) {
        for delimiter in [INPUT_DELIMITER, OUTPUT_DELIMITER] {
            let ends = delta[state].targets(delimiter).iter().map(|next| {
                if is_start(*next) {
                    slice::from_ref(next)
                } else {
                    delta[*next].targets(delimiter)
                }
            });

            let targets = union.unite(ends);

            if !targets.is_empty() {
                joined.push((state, Entry::from_sorted(delimiter.into(), targets)));
            }
        }
    }

    let delta = &mut nft.automaton_mut().delta;

    for post in delta.posts_mut() {
        for delimiter in [INPUT_DELIMITER, OUTPUT_DELIMITER] {
            post.take(delimiter);
        }
    }

    for (state, entry) in joined {
        delta.insert_entry(state, entry);
    }
}

/// The words on one tape of a transducer with two.
///
/// A round becomes one transition, and so does a jump. It may read nothing under [`EPSILON`](Symbol::EPSILON).
pub(super) fn project(nft: &IntervalNft, tape: Level) -> IntervalNfa {
    let automaton = nft.automaton();
    let is_start = |state: State| nft.levels().level(state) == Level::ZERO;

    let mut delta = Delta::with_states(automaton.num_states());
    let mut builder = IntervalPostBuilder::new();

    for start in automaton.states().filter(|&state| is_start(state)) {
        for first in &automaton.delta[start] {
            for &next in first.targets() {
                if is_start(next) {
                    builder.insert(first.key(), next);
                    continue;
                }

                for second in &automaton.delta[next] {
                    let read = if tape == Level::ZERO { first } else { second };
                    builder.insert_all(read.key(), second.targets());
                }
            }
        }

        *delta.post_mut(start) = builder.build();
    }

    let mut words = IntervalNfa {
        delta,
        initial: automaton.initial.clone(),
        finals: automaton.finals.clone(),
    };

    words.trim();

    words
}

/// An automaton for the same words without transitions that read nothing, and with few states.
///
/// A projection forgets the other tape, so its minimal automaton is often far smaller than what the bisimulation leaves.
pub(super) fn reduced(mut words: IntervalNfa) -> IntervalNfa {
    let reads_nothing = words.delta.posts().iter().any(Post::has_epsilon);

    if reads_nothing {
        // The fewer states there are, the fewer transitions they take over from each other.
        (words, _) = words.reduce_by_bisimulation();
        words.remove_epsilon(Symbol::EPSILON);
    }

    minimal_if_smaller(&words).unwrap_or_else(|| words.reduce_by_bisimulation().0)
}

fn size_of_reduction(reduction: &IntervalNfa) -> usize {
    reduction.num_states() + 3 * reduction.delta.num_transitions()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transducer that reads a word of `len` symbols and writes the same one.
    fn copying(len: u32) -> IntervalNft {
        let symbols = (0..2 * len).map(|index| Symbol::new(index / 2));
        let word = IntervalNfa::from_word(symbols);

        IntervalNft::from_interleaved(word, 2).unwrap()
    }

    #[test]
    fn full_cache() {
        let mut cache = ProjectionCache::with_capacity(400);
        let mut words_on = |len: u32| {
            // Both tapes have the same words, so the second one finds them.
            cache.segment(copying(len)).unwrap();
            assert!(cache.size <= cache.capacity);

            let sizes = cache
                .reductions
                .iter()
                .map(|(projection, reduction)| projection.size() + size_of_reduction(reduction));

            assert_eq!(cache.size, sizes.sum::<usize>());

            let lens = cache
                .reductions
                .iter()
                .map(|(projection, _)| projection.transitions.len());

            lens.collect::<Vec<_>>()
        };

        assert_eq!(words_on(10), [10]);
        assert_eq!(words_on(20), [20, 10]);
        assert_eq!(words_on(10), [10, 20]);
        assert_eq!(words_on(19), [19, 10]);
        assert_eq!(words_on(100), [19, 10]);
    }
}
