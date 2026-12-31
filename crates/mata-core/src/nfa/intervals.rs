//! Automata over intervals and automata over symbols, turned into each other.
//!
//! An automaton over symbols either has a transition for each symbol of an interval, or for each class of symbols of an
//! [`AlphabetPartition`]. Algorithms that need single symbols run on the classes, by [`run_on_classes`].

use std::collections::BTreeSet;

use crate::delta::{Entry, Post};
use crate::{Automaton, Delta, Interval, IntervalNfa, Key, Nfa, Symbol, Word};

/// Symbols in a row with the same targets become one interval.
impl From<&Nfa> for IntervalNfa {
    fn from(nfa: &Nfa) -> IntervalNfa {
        convert(nfa, |entry, post| {
            post.push(Entry::from_sorted(entry.key().into(), entry.targets()));
        })
    }
}

impl IntervalNfa {
    /// The automaton with a transition under every symbol of each interval.
    ///
    /// An interval can have billions of symbols. An [`AlphabetPartition`] takes one symbol for many instead.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, Symbol};
    ///
    /// let mut nfa = IntervalNfa::new();
    /// nfa.delta.insert(0, Interval::try_from('a'..='c')?, 0);
    ///
    /// let expanded = nfa.to_nfa();
    /// assert_eq!(expanded.delta.used_keys(), b"abc".map(Symbol::from));
    /// assert!(IntervalNfa::from(&expanded).is_identical(&nfa));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn to_nfa(&self) -> Nfa {
        convert(self, |entry, post| {
            for symbol in entry.key().symbols() {
                post.push(Entry::from_sorted(symbol, entry.targets()));
            }
        })
    }
}

/// A division of all symbols into classes, made for a list of intervals. No interval of the list has only a part of a
/// class, so one symbol can stand for each class.
///
/// There are as few classes as possible, and each of them is an interval. They are numbered in increasing order, so an
/// algorithm on automata over symbols can run on the numbers in place of the symbols, even if it depends on their
/// order. [`EPSILON`](Symbol::EPSILON) is a class of its own and its own number.
///
/// The module [`mintermization`](crate::mintermization) does the same for formulas over bits.
///
/// ```
/// use mata_core::nfa::AlphabetPartition;
/// use mata_core::{Interval, IntervalNfa};
///
/// let interval = |start: u32, end: u32| Interval::new(start, end);
/// let mut nfa = IntervalNfa::new();
/// nfa.delta.insert(0, interval(10, 59)?, 0);
/// nfa.delta.insert(1, interval(40, 99)?, 1);
///
/// // The classes are the symbols below 10, those up to 39, up to 59, up to 99, and all others.
/// let partition = AlphabetPartition::from_iter(nfa.delta.used_keys());
/// assert_eq!(partition.numbers(interval(10, 59)?), interval(1, 2)?);
/// assert_eq!(partition.interval(2_u32), Some(interval(40, 59)?));
///
/// let numbered = partition.to_nfa(&nfa);
/// assert_eq!(numbered.delta.num_transitions(), 4);
/// assert!(partition.from_nfa(&numbered).is_some_and(|converted| converted.is_identical(&nfa)));
/// # Ok::<(), mata_core::IntervalError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphabetPartition {
    /// The first symbol of every class, sorted. The first one is 0 and the last one is `EPSILON`.
    starts: Vec<Symbol>,
}

impl AlphabetPartition {
    /// The number of classes, among them the one of [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub fn num_classes(&self) -> usize {
        self.starts.len()
    }

    /// The first symbol of every class, sorted.
    #[must_use]
    pub fn starts(&self) -> &[Symbol] {
        &self.starts
    }

    /// The number of the class with `symbol`.
    #[must_use]
    pub fn number(&self, symbol: impl Into<Symbol>) -> Symbol {
        let symbol = symbol.into();

        if symbol.is_epsilon() {
            return symbol;
        }

        let num_started = self.starts.partition_point(|&start| start <= symbol);

        symbol_at(num_started - 1)
    }

    /// The numbers of the classes with a symbol of `interval`.
    #[must_use]
    pub fn numbers(&self, interval: impl Into<Interval>) -> Interval {
        let interval = interval.into();
        Interval::between(self.number(interval.start()), self.number(interval.end()))
    }

    /// The symbols of the class with this number, or `None` if there is no such class.
    #[must_use]
    pub fn interval(&self, number: impl Into<Symbol>) -> Option<Interval> {
        let number = number.into();

        if number.is_epsilon() {
            return Some(Interval::EPSILON);
        }

        let start = number.value() as usize;
        let &[start, next] = self.starts.get(start..)?.first_chunk()?;

        Some(Interval::between(start, Symbol::new(next.value() - 1)))
    }

    /// The numbers of all classes with a symbol of one of `intervals`.
    #[must_use]
    pub fn to_symbols(
        &self,
        intervals: impl IntoIterator<Item: Into<Interval>>,
    ) -> BTreeSet<Symbol> {
        intervals
            .into_iter()
            .flat_map(|interval| self.numbers(interval).symbols())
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

    /// The automaton that reads the number of a class where `nfa` reads the symbols of the class.
    ///
    /// An interval with only some symbols of a class counts as if it had all of them.
    #[must_use]
    pub fn to_nfa(&self, nfa: &IntervalNfa) -> Nfa {
        convert(nfa, |entry, post| {
            for number in self.numbers(entry.key()).symbols() {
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

/// The partition without intervals to respect, which has one class for all symbols but [`EPSILON`](Symbol::EPSILON).
impl Default for AlphabetPartition {
    fn default() -> AlphabetPartition {
        AlphabetPartition {
            starts: vec![Symbol::new(0), Symbol::EPSILON],
        }
    }
}

/// The partition whose classes every interval has as a whole or not at all.
impl<T: Into<Interval>> FromIterator<T> for AlphabetPartition {
    fn from_iter<I: IntoIterator<Item = T>>(intervals: I) -> AlphabetPartition {
        let AlphabetPartition { mut starts } = AlphabetPartition::default();

        for interval in intervals {
            let interval = interval.into();
            starts.push(interval.start());
            starts.extend(after(interval));
        }

        starts.sort_unstable();
        starts.dedup();

        AlphabetPartition { starts }
    }
}

/// The number of the class at `index`.
fn symbol_at(index: usize) -> Symbol {
    Symbol::new(u32::try_from(index).expect("there are fewer classes than symbols"))
}

/// The symbol after the last one of `interval`.
fn after(interval: Interval) -> Option<Symbol> {
    interval.end().value().checked_add(1).map(Symbol::new)
}

/// The automaton with the interval that `interval` has for a symbol in place of each symbol. `None` if there is none
/// for one of them. The intervals are in the same order as the symbols.
pub(crate) fn with_intervals(
    nfa: &Nfa,
    interval: impl Fn(Symbol) -> Option<Interval>,
) -> Option<IntervalNfa> {
    let mut delta = Delta::with_states(nfa.num_states());
    let mut collected = Post::new();

    for (post, converted) in nfa.delta.posts().iter().zip(delta.posts_mut()) {
        for entry in with_targets(post) {
            let interval = interval(entry.key())?;
            collected.push(Entry::from_sorted(interval, entry.targets()));
        }

        converted.append_all(&mut collected);
    }

    Some(nfa.with_delta(delta))
}

/// The automaton with the same states, where `push` adds the transitions for each entry to the post of its state.
pub(crate) fn convert<K: Key, L: Key>(
    automaton: &Automaton<K>,
    push: impl Fn(&Entry<K>, &mut Post<L>),
) -> Automaton<L> {
    let mut delta = Delta::with_states(automaton.num_states());
    // Its entries move to a block of the right size at the end of every post.
    let mut collected = Post::new();

    for (post, converted) in automaton.delta.posts().iter().zip(delta.posts_mut()) {
        for entry in with_targets(post) {
            push(entry, &mut collected);
        }

        converted.append_all(&mut collected);
    }

    automaton.with_delta(delta)
}

/// The entries of `post`, without those that have no targets, which only the C++ API can store.
fn with_targets<K: Key>(post: &Post<K>) -> impl Iterator<Item = &Entry<K>> {
    post.iter().filter(|entry| !entry.targets().is_empty())
}

/// Runs `algorithm` on the automaton that reads the numbers of the classes of a partition instead, see
/// [`run_on_symbols`](Key::run_on_symbols).
pub(crate) fn run_on_classes<T, E>(
    nfa: &IntervalNfa,
    symbols: Option<&[Interval]>,
    algorithm: impl FnOnce(&Nfa, Option<&[Symbol]>) -> Result<(Nfa, T), E>,
) -> Result<(IntervalNfa, T), E> {
    let partition = nfa
        .delta
        .used_keys()
        .iter()
        .chain(symbols.unwrap_or_default())
        .collect::<AlphabetPartition>();

    let symbols = symbols.map(|symbols| Vec::from_iter(partition.to_symbols(symbols)));
    let (result, rest) = algorithm(&partition.to_nfa(nfa), symbols.as_deref())?;
    let result = partition.from_nfa(&result);

    Ok((result.expect("no algorithm adds symbols"), rest))
}
