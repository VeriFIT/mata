//! Intervals of symbols and sets of them.

use std::cmp::Ordering;
use std::ops::{Deref, RangeInclusive};
use std::{fmt, slice};

use thiserror::Error;

use crate::Symbol;

/// Why two symbols are not the ends of an [`Interval`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum IntervalError {
    /// The first symbol is above the last one.
    #[error("an interval with lo > hi")]
    Empty,
    /// The interval would have [`EPSILON`](Symbol::EPSILON) and other symbols.
    #[error("an interval joins ordinary symbols and EPSILON")]
    JoinsEpsilon,
}

/// The symbols from one to another, both of them included.
///
/// [`EPSILON`](Symbol::EPSILON) reads nothing, so it is never in an interval with other symbols. Functions that take an
/// interval also take a single symbol, such as `b'a'`.
///
/// ```
/// use mata_types::{Interval, IntervalError};
///
/// let letters = Interval::try_from('a'..='z')?;
/// assert_eq!(letters, Interval::new('a', 'z')?);
/// assert_eq!(letters.intersection('k'), Some(Interval::from('k')));
/// # Ok::<(), IntervalError>(())
/// ```
//
// The C++ API reads and writes the same bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[repr(C)]
pub struct Interval {
    start: Symbol,
    end: Symbol,
}

impl Interval {
    /// The interval with only [`EPSILON`](Symbol::EPSILON).
    pub const EPSILON: Interval = Interval {
        start: Symbol::EPSILON,
        end: Symbol::EPSILON,
    };

    /// All symbols.
    #[doc(hidden)]
    pub const ALL: [Interval; 2] = [
        Interval {
            start: Symbol::new(0),
            end: Symbol::DONT_CARE,
        },
        Interval::EPSILON,
    ];

    /// The symbols from `start` to `end`.
    ///
    /// ```
    /// use mata_types::{Interval, IntervalError};
    ///
    /// let letters = Interval::new(b'a', b'z')?;
    /// assert!(letters.contains(b'k'));
    /// assert_eq!(letters.num_symbols(), 26);
    ///
    /// assert_eq!(Interval::new(b'z', b'a'), Err(IntervalError::Empty));
    /// # Ok::<(), IntervalError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`IntervalError`] if `end` is below `start`, or if it is `EPSILON` and `start` is not.
    pub fn new(
        start: impl Into<Symbol>,
        end: impl Into<Symbol>,
    ) -> Result<Interval, IntervalError> {
        let start = start.into();
        let end = end.into();

        if start > end {
            Err(IntervalError::Empty)
        } else if end.is_epsilon() && !start.is_epsilon() {
            Err(IntervalError::JoinsEpsilon)
        } else {
            Ok(Interval { start, end })
        }
    }

    /// The symbols from `start` to `end`, which are known to be the ends of an interval.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn between(start: Symbol, end: Symbol) -> Interval {
        debug_assert!(Interval::new(start, end).is_ok());
        Interval { start, end }
    }

    /// The first symbol.
    #[inline]
    #[must_use]
    pub const fn start(self) -> Symbol {
        self.start
    }

    /// The last symbol.
    #[inline]
    #[must_use]
    pub const fn end(self) -> Symbol {
        self.end
    }

    /// Whether `symbol` is in the interval.
    #[inline]
    #[must_use]
    pub fn contains(self, symbol: impl Into<Symbol>) -> bool {
        let symbol = symbol.into();
        self.start <= symbol && symbol <= self.end
    }

    /// The number of symbols in the interval.
    #[must_use]
    pub fn num_symbols(self) -> u64 {
        u64::from(self.end.value() - self.start.value()) + 1
    }

    /// The symbols in the interval in increasing order.
    pub fn symbols(self) -> impl Iterator<Item = Symbol> + Clone {
        (self.start.value()..=self.end.value()).map(Symbol::new)
    }

    /// Whether the interval is [`EPSILON`](Interval::EPSILON).
    #[inline]
    #[must_use]
    pub const fn is_epsilon(self) -> bool {
        self.start.is_epsilon()
    }

    /// The symbols that are in both intervals.
    #[inline]
    #[must_use]
    pub fn intersection(self, other: impl Into<Interval>) -> Option<Interval> {
        let other = other.into();
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);

        (start <= end).then_some(Interval { start, end })
    }

    /// The symbols that are below `symbol`.
    #[inline]
    #[must_use]
    pub fn below(self, symbol: impl Into<Symbol>) -> Option<Interval> {
        let symbol = symbol.into();

        (self.start < symbol).then(|| Interval {
            start: self.start,
            end: self.end.min(Symbol::new(symbol.value() - 1)),
        })
    }

    /// The symbols that are above `symbol`.
    #[inline]
    #[must_use]
    pub fn above(self, symbol: impl Into<Symbol>) -> Option<Interval> {
        let symbol = symbol.into();

        (symbol < self.end).then(|| Interval {
            start: self.start.max(Symbol::new(symbol.value() + 1)),
            end: self.end,
        })
    }

    /// The symbols below `symbol` and the others, each of them as one interval if there are any.
    pub fn split_before(self, symbol: impl Into<Symbol>) -> impl Iterator<Item = Interval> {
        let symbol = symbol.into();
        let others = Interval {
            start: symbol,
            end: Symbol::EPSILON,
        };

        [self.below(symbol), self.intersection(others)]
            .into_iter()
            .flatten()
    }

    /// Both ends as one number, which is faster to compare than two.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn bounds(self) -> u64 {
        u64::from(self.start.value()) << 32 | u64::from(self.end.value())
    }

    /// The symbols of this interval and of `next` as one interval, if there is no other symbol between them.
    ///
    /// `next` does not start below this interval. `EPSILON` stays apart from other symbols.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn with_next(self, next: Interval) -> Option<Interval> {
        let is_near = next.start.value() <= self.end.value().saturating_add(1);

        (is_near && self.is_epsilon() == next.is_epsilon()).then(|| Interval {
            start: self.start,
            end: self.end.max(next.end),
        })
    }
}

/// Two symbols that are not the ends of an interval are an error.
#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Interval {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Interval, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename = "Interval")]
        struct Ends {
            start: Symbol,
            end: Symbol,
        }

        let ends = Ends::deserialize(deserializer)?;

        Interval::new(ends.start, ends.end).map_err(serde::de::Error::custom)
    }
}

/// Compares the first symbols, and the last ones if they are equal.
//
// A derived order is slower.
impl Ord for Interval {
    #[inline]
    fn cmp(&self, other: &Interval) -> Ordering {
        self.bounds().cmp(&other.bounds())
    }
}

impl PartialOrd for Interval {
    #[inline]
    fn partial_cmp(&self, other: &Interval) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The interval with only this symbol.
impl From<Symbol> for Interval {
    #[inline]
    fn from(symbol: Symbol) -> Interval {
        Interval {
            start: symbol,
            end: symbol,
        }
    }
}

/// Defines the interval with only one symbol for the types that become a symbol by themselves.
macro_rules! from_symbol {
    ($($symbol:ty),*) => {
        $(
            /// The interval with only this symbol.
            impl From<$symbol> for Interval {
                #[inline]
                fn from(symbol: $symbol) -> Interval {
                    Symbol::from(symbol).into()
                }
            }
        )*
    };
}

from_symbol!(&Symbol, u8, &u8, char, &char, u32, &u32);

/// Lets functions that take intervals take borrowed ones.
impl From<&Interval> for Interval {
    #[inline]
    fn from(&interval: &Interval) -> Interval {
        interval
    }
}

/// The symbols of a range, such as `'a'..='z'`.
impl<S: Into<Symbol>> TryFrom<RangeInclusive<S>> for Interval {
    type Error = IntervalError;

    /// Fails as [`new`](Interval::new) does.
    fn try_from(range: RangeInclusive<S>) -> Result<Interval, IntervalError> {
        let (start, end) = range.into_inner();
        Interval::new(start, end)
    }
}

/// Prints `97` or `[97-122]`.
impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.start == self.end {
            write!(f, "{}", self.start)
        } else {
            write!(f, "[{}-{}]", self.start, self.end)
        }
    }
}

/// A set of symbols, kept as sorted intervals.
///
/// It dereferences to the slice of the intervals. They are as long as possible, so there is a symbol between any two of
/// them that is not in the set. Only the interval [`EPSILON`](Interval::EPSILON) can come right after another one.
///
/// ```
/// use mata_types::{Interval, IntervalSet};
///
/// let mut set = IntervalSet::from([Interval::new('n', 'z')?, Interval::new('a', 'l')?]);
/// assert_eq!(set.len(), 2);
///
/// set.extend(['m']);
/// assert_eq!(*set, [Interval::new('a', 'z')?]);
/// # Ok::<(), mata_types::IntervalError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct IntervalSet {
    intervals: Vec<Interval>,
}

impl IntervalSet {
    /// The empty set.
    #[must_use]
    pub const fn new() -> IntervalSet {
        IntervalSet {
            intervals: Vec::new(),
        }
    }

    /// The symbols that are not in the set, without [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub fn complement(&self) -> IntervalSet {
        let mut intervals = Vec::with_capacity(self.len() + 1);
        let mut rest = Interval::new(Symbol::new(0), Symbol::DONT_CARE).ok();

        for interval in self {
            let Some(part) = rest else { break };
            intervals.extend(part.below(interval.start));
            rest = part.above(interval.end);
        }

        intervals.extend(rest);

        IntervalSet { intervals }
    }

    /// The number of symbols in the set.
    #[must_use]
    pub fn num_symbols(&self) -> u64 {
        self.iter().copied().map(Interval::num_symbols).sum()
    }

    /// Sorts the intervals and joins those that one interval can stand for.
    fn join(&mut self) {
        self.intervals.sort_unstable();
        self.intervals.dedup_by(|next, interval| {
            let joined = interval.with_next(*next);

            if let Some(joined) = joined {
                *interval = joined;
            }

            joined.is_some()
        });
    }
}

impl Deref for IntervalSet {
    type Target = [Interval];

    fn deref(&self) -> &[Interval] {
        &self.intervals
    }
}

impl<'a> IntoIterator for &'a IntervalSet {
    type Item = &'a Interval;
    type IntoIter = slice::Iter<'a, Interval>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The intervals may come in any order and overlap.
impl<T: Into<Interval>> Extend<T> for IntervalSet {
    fn extend<I: IntoIterator<Item = T>>(&mut self, intervals: I) {
        self.intervals.extend(intervals.into_iter().map(Into::into));
        self.join();
    }
}

/// The intervals may come in any order and overlap.
impl<T: Into<Interval>> FromIterator<T> for IntervalSet {
    fn from_iter<I: IntoIterator<Item = T>>(intervals: I) -> IntervalSet {
        let mut set = IntervalSet::new();
        set.extend(intervals);

        set
    }
}

/// For sets written by hand, such as `[b'a', b'b']`.
impl<T: Into<Interval>, const N: usize> From<[T; N]> for IntervalSet {
    fn from(intervals: [T; N]) -> IntervalSet {
        intervals.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// Symbols from both ends of their range.
    const SYMBOLS: [u32; 8] = [
        0,
        1,
        2,
        3,
        u32::MAX - 3,
        u32::MAX - 2,
        u32::MAX - 1,
        u32::MAX,
    ];

    fn intervals() -> Vec<Interval> {
        SYMBOLS
            .iter()
            .flat_map(|&start| SYMBOLS.map(|end| Interval::new(start, end)))
            .flatten()
            .collect()
    }

    fn symbols(interval: Interval) -> BTreeSet<u32> {
        SYMBOLS
            .into_iter()
            .filter(|&symbol| interval.contains(symbol))
            .collect()
    }

    #[test]
    fn valid_intervals() {
        let new = |start, end| Interval::new(start, end);

        assert_eq!(new(2, 1), Err(IntervalError::Empty));
        assert_eq!(new(u32::MAX, 0), Err(IntervalError::Empty));
        assert_eq!(new(0, u32::MAX), Err(IntervalError::JoinsEpsilon));
        assert_eq!(new(u32::MAX, u32::MAX), Ok(Interval::EPSILON));
        assert_eq!(
            new(0, u32::MAX - 1).map(Interval::num_symbols),
            Ok(u64::from(u32::MAX))
        );
        assert_eq!(new(3, 3), Ok(Interval::from(Symbol::new(3))));
    }

    #[test]
    fn parts_of_intervals() {
        for interval in intervals() {
            for other in intervals() {
                let shared = interval.intersection(other).map_or_default(symbols);

                assert_eq!(shared, &symbols(interval) & &symbols(other));
            }

            for symbol in SYMBOLS {
                let below = interval.below(symbol).map(symbols);
                let above = interval.above(symbol).map(symbols);
                let mut expected = symbols(interval);
                let expected_above = expected.split_off(&symbol.saturating_add(1));
                expected.remove(&symbol);

                assert_eq!(below.unwrap_or_default(), expected);

                let has_above = symbol != u32::MAX;
                assert_eq!(
                    above.is_some(),
                    has_above && interval.end().value() > symbol
                );
                assert_eq!(
                    above.unwrap_or_default(),
                    if has_above {
                        expected_above
                    } else {
                        BTreeSet::new()
                    }
                );
            }
        }
    }

    #[test]
    fn sets() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        let intervals = intervals();

        for _ in 0..1000 {
            let chosen = (0..rng.random_range(0..5))
                .map(|_| intervals[rng.random_range(0..intervals.len())])
                .collect::<Vec<_>>();

            let set = chosen.iter().copied().collect::<IntervalSet>();
            let expected = chosen
                .iter()
                .copied()
                .flat_map(symbols)
                .collect::<BTreeSet<_>>();

            assert_eq!(
                set.iter()
                    .copied()
                    .flat_map(symbols)
                    .collect::<BTreeSet<_>>(),
                expected
            );

            let is_ordinary = |symbol: &u32| *symbol != u32::MAX && !expected.contains(symbol);
            let complement = set.complement();
            assert_eq!(
                complement
                    .iter()
                    .copied()
                    .flat_map(symbols)
                    .collect::<BTreeSet<_>>(),
                SYMBOLS.into_iter().filter(is_ordinary).collect()
            );

            let num_epsilon = u64::from(!expected.contains(&u32::MAX));
            assert_eq!(
                set.num_symbols() + complement.num_symbols() + num_epsilon,
                1 << 32
            );

            let are_apart = |pair: &[Interval]| {
                pair[0].end().value() + 1 < pair[1].start().value() || pair[1].is_epsilon()
            };
            assert!(set.windows(2).all(are_apart));
        }
    }

    #[test]
    fn ranges() {
        assert_eq!(Interval::try_from(2..=7_u32), Interval::new(2_u32, 7_u32));
        assert_eq!(Interval::try_from(b'a'..=b'a'), Ok(Interval::from('a')));
        assert_eq!(Interval::try_from('b'..='a'), Err(IntervalError::Empty));
        assert_eq!(
            Interval::try_from(Symbol::new(0)..=Symbol::EPSILON),
            Err(IntervalError::JoinsEpsilon)
        );
    }

    #[test]
    fn extended_sets() {
        let mut set = IntervalSet::from(*b"xac");
        assert_eq!(*set, b"acx".map(Interval::from));

        // The first symbol is in the set already, and the last one joins two intervals.
        set.extend(['a', 'b']);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [&Interval::new('a', 'c').unwrap(), &Interval::from('x')]
        );
        assert_eq!(set, ('a'..='c').chain(['x']).collect());
        assert_eq!(set, set.iter().rev().collect());
    }

    #[test]
    fn printed_intervals() {
        let printed = |start, end| {
            Interval::new(Symbol::new(start), Symbol::new(end)).map(|interval| interval.to_string())
        };

        assert_eq!(printed(7, 7).as_deref(), Ok("7"));
        assert_eq!(printed(7, 9).as_deref(), Ok("[7-9]"));
    }
}
