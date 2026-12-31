//! Transducers over symbols and over intervals made from each other.

use std::collections::BTreeSet;
use std::iter;

use crate::delta::Entry;
use crate::nfa::{AlphabetPartition, convert, with_intervals};
use crate::{
    Interval, IntervalNfa, IntervalNft, LimitExceeded, Limits, Nfa, Nft, State, Symbol, Word,
};

impl From<&Nft> for IntervalNft {
    fn from(nft: &Nft) -> IntervalNft {
        nft.with_automaton(IntervalNfa::from(nft.automaton()))
    }
}

impl IntervalNft {
    /// The transducer with a transition under every symbol of each interval.
    ///
    /// An interval can have billions of symbols. An [`NftPartition`] takes one symbol for many instead.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, IntervalNft, Symbol};
    ///
    /// let mut nfa = IntervalNfa::new();
    /// nfa.delta.insert(0, Interval::new(1_u32, 3_u32)?, 0);
    ///
    /// let nft = IntervalNft::from(nfa);
    /// let expanded = nft.to_nft();
    /// assert_eq!(expanded.automaton().delta.used_keys(), [1, 2, 3].map(Symbol::new));
    /// assert!(IntervalNft::from(&expanded).is_identical(&nft));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn to_nft(&self) -> Nft {
        self.with_automaton(self.automaton().to_nfa())
    }

    /// Does the same as [`to_nft`](IntervalNft::to_nft), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn to_nft_within(&self, limits: &Limits) -> Result<Nft, LimitExceeded> {
        if *limits != Limits::NONE {
            let num_transitions = self
                .automaton()
                .delta
                .posts()
                .iter()
                .flatten()
                .map(|entry| entry.targets().len() as u64 * entry.key().num_symbols())
                .sum::<u64>();

            let num_transitions = usize::try_from(num_transitions).unwrap_or(usize::MAX);
            limits.check_size(self.num_states(), num_transitions)?;
        }

        Ok(self.to_nft())
    }

    /// The intervals of all transitions, where every symbol of a jump is an interval of its own.
    ///
    /// They are for an [`NftPartition`].
    pub fn separated_intervals(&self) -> impl Iterator<Item = Interval> {
        let levels = self.levels();
        let posts = self.automaton().delta.posts().iter().enumerate();

        posts.flat_map(move |(source, post)| {
            let level = levels.level(State::from_index(source));

            post.iter().flat_map(move |entry| {
                let is_jump = entry
                    .targets()
                    .iter()
                    .any(|&target| !levels.are_adjacent(level, levels.level(target)));

                let single = is_jump.then(|| entry.key().symbols().map(Interval::from));
                let whole = (!is_jump).then(|| entry.key());

                single.into_iter().flatten().chain(whole)
            })
        })
    }
}

/// A division of all symbols into classes, made for the intervals of a transducer. No interval has only a part of a
/// class, so one symbol can stand for each class.
///
/// It is an [`AlphabetPartition`] with one difference. As [`DONT_CARE`](Symbol::DONT_CARE) stands for other symbols in
/// a transducer, it is a class of its own and its own number, like [`EPSILON`](Symbol::EPSILON). The module
/// [`mintermization`](crate::mintermization) has the classes for formulas over bits.
///
/// A jump reads the same symbol from all of its levels, but a path under the number of a class can read a different
/// symbol of the class at every transition. So an algorithm that replaces jumps by paths needs a class for each symbol
/// of a jump. The [`separated_intervals`](IntervalNft::separated_intervals) give such a partition.
///
/// ```
/// use mata_core::nft::NftPartition;
/// use mata_core::{Interval, IntervalNfa, IntervalNft, Levels};
///
/// let interval = |start: u32, end: u32| Interval::new(start, end);
/// let mut automaton = IntervalNfa::new();
/// automaton.delta.insert(0, interval(10, 99)?, 1);
/// automaton.delta.insert(1, interval(40, 59)?, 0);
/// automaton.delta.insert(0, interval(7, 8)?, 0);
/// let nft = IntervalNft::new(automaton, Levels::new(2, [0, 1]))?;
///
/// let partition = NftPartition::from_iter(nft.automaton().delta.used_keys());
/// assert_eq!(partition.interval(partition.number(7_u32)), Some(interval(7, 8)?));
/// let numbered = partition.to_nft(&nft);
/// assert!(partition.from_nft(&numbered).is_some_and(|converted| converted.is_identical(&nft)));
///
/// // The transition under the interval from 7 to 8 is a jump.
/// let partition = nft.separated_intervals().collect::<NftPartition>();
/// assert_eq!(partition.interval(partition.number(7_u32)), Some(interval(7, 7)?));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NftPartition {
    /// The classes, where the one of `DONT_CARE` has a number like the others.
    classes: AlphabetPartition,
}

impl NftPartition {
    /// The number of classes without those of [`DONT_CARE`](Symbol::DONT_CARE) and [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub fn num_classes(&self) -> usize {
        self.classes.num_classes() - 2
    }

    /// The first symbol of every class, sorted, among them [`DONT_CARE`](Symbol::DONT_CARE) and
    /// [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub fn starts(&self) -> &[Symbol] {
        self.classes.starts()
    }

    /// The number of the class with `symbol`.
    #[must_use]
    pub fn number(&self, symbol: impl Into<Symbol>) -> Symbol {
        let symbol = symbol.into();

        if symbol == Symbol::DONT_CARE {
            symbol
        } else {
            self.classes.number(symbol)
        }
    }

    /// The numbers of the classes with a symbol of `interval`, sorted.
    pub fn numbers<I: Into<Interval>>(
        &self,
        interval: I,
    ) -> impl Iterator<Item = Symbol> + Clone + use<I> {
        let interval = interval.into();

        let ordinary = if interval.is_epsilon() {
            Some(interval)
        } else {
            interval
                .below(Symbol::DONT_CARE)
                .map(|part| self.classes.numbers(part))
        };

        let dont_care = interval
            .contains(Symbol::DONT_CARE)
            .then_some(Symbol::DONT_CARE);

        ordinary
            .into_iter()
            .flat_map(Interval::symbols)
            .chain(dont_care)
    }

    /// The symbols of the class with this number, or `None` if there is no such class.
    #[must_use]
    pub fn interval(&self, number: impl Into<Symbol>) -> Option<Interval> {
        let number = number.into();

        if number == Symbol::DONT_CARE {
            return Some(number.into());
        }

        self.classes
            .interval(number)
            .filter(|class| class.start() != Symbol::DONT_CARE)
    }

    /// The numbers of all classes with a symbol of one of `intervals`.
    #[must_use]
    pub fn to_symbols(
        &self,
        intervals: impl IntoIterator<Item: Into<Interval>>,
    ) -> BTreeSet<Symbol> {
        intervals
            .into_iter()
            .flat_map(|interval| self.numbers(interval))
            .collect()
    }

    /// The word with the first symbol of a class in place of each number in `word`. `None` if there is no class with
    /// one of them.
    #[must_use]
    pub fn to_word(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> Option<Word> {
        word.into_iter()
            .map(|number| self.interval(number).map(Interval::start))
            .collect()
    }

    /// The transducer that reads the number of a class where `nft` reads the symbols of the class.
    ///
    /// An interval with only some symbols of a class counts as if it had all of them.
    #[must_use]
    pub fn to_nft(&self, nft: &IntervalNft) -> Nft {
        nft.with_automaton(self.to_nfa(nft.automaton()))
    }

    /// The transducer that reads the symbols of a class where `nft` reads the number of the class. `None` if `nft`
    /// reads something that is not the number of a class.
    #[must_use]
    pub fn from_nft(&self, nft: &Nft) -> Option<IntervalNft> {
        let automaton = self.from_nfa(nft.automaton())?;
        Some(nft.with_automaton(automaton))
    }

    /// The automaton that reads the number of a class where `nfa` reads the symbols of the class.
    #[must_use]
    pub fn to_nfa(&self, nfa: &IntervalNfa) -> Nfa {
        convert(nfa, |entry, post| {
            for number in self.numbers(entry.key()) {
                post.push_or_merge(Entry::from_sorted(number, entry.targets()));
            }
        })
    }

    /// The automaton that reads the symbols of a class where `nfa` reads the number of the class. `None` if `nfa` reads
    /// something that is not the number of a class.
    #[must_use]
    pub fn from_nfa(&self, nfa: &Nfa) -> Option<IntervalNfa> {
        with_intervals(nfa, |number| self.interval(number))
    }
}

/// The partition without intervals to respect, which has one class for all symbols but
/// [`DONT_CARE`](Symbol::DONT_CARE) and [`EPSILON`](Symbol::EPSILON).
impl Default for NftPartition {
    fn default() -> NftPartition {
        NftPartition::from_iter(iter::empty::<Interval>())
    }
}

/// The partition whose classes every interval has as a whole or not at all, except for the one of
/// [`DONT_CARE`](Symbol::DONT_CARE).
impl<T: Into<Interval>> FromIterator<T> for NftPartition {
    fn from_iter<I: IntoIterator<Item = T>>(intervals: I) -> NftPartition {
        let intervals = intervals.into_iter().map(Into::into);
        let classes = intervals.chain([Interval::from(Symbol::DONT_CARE)]);

        NftPartition {
            classes: classes.collect(),
        }
    }
}
