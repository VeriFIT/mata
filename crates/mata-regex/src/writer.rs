//! Turning an automaton into a regular expression.
//!
//! The states are eliminated one by one. Each pair of an edge to the state and an edge from it becomes an edge with
//! both labels, until a single edge is left, whose label is the expression.
//!
//! The order of the elimination decides how long the expression gets. The state that adds the least to the length of
//! the labels goes first, which is the heuristic of Delgado and Morais. The conversion of an automaton by [`TryFrom`]
//! and [`from_nfa`](Regex::from_nfa) try only this order, [`short_from_nfa`](Regex::short_from_nfa) tries many and has
//! more rules that simplify.

mod builder;
mod tree;

use std::borrow::Borrow;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::{iter, mem};

use mata_core::alphabet::AlphabetError;
use mata_core::nfa::{AlphabetPartition, Direction};
use mata_core::{Automaton, Interval, IntervalNfa, Key, Limits, Nfa, Renaming, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};
use rustc_hash::FxHashMap;
use thiserror::Error;

use crate::tree::Count;
use builder::{Builder, Style};
use tree::{CharRange, EMPTY_LANGUAGE, ExprId, ExprTree};

/// The largest character of the strings in SMT-LIB.
const MAX_SMTLIB_CHAR: char = '\u{2FFFF}';

/// Other automata of the same language are of no use for an automaton with more states.
const MAX_STATES_OF_EQUIVALENTS: usize = 256;

/// How many random orders are tried on each automaton.
const NUM_RANDOM_ORDERS: u64 = 24;

/// The random factors of weights are from this number to its double.
const RANDOM_SCALE: i128 = 1 << 16;

/// An automaton that cannot be turned into a regular expression.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ToRegexError {
    /// A symbol whose number is not a code point of Unicode or is that of a surrogate.
    #[error("symbol {} is not a Unicode scalar value", .symbol.value())]
    NotAChar {
        /// The symbol.
        symbol: Symbol,
    },
    /// A symbol with a name that does not consist of a single character.
    #[error("the name '{name}' of symbol {} is not a single character", .symbol.value())]
    LongName {
        /// The symbol.
        symbol: Symbol,
        /// Its name.
        name: String,
    },
    /// A symbol without a name.
    #[error(transparent)]
    Alphabet(#[from] AlphabetError),
    /// A character that the strings of SMT-LIB do not have.
    #[error("symbol exceeds the SMT-LIB character range")]
    NotInSmtLib,
    /// An automaton whose expressions are too large.
    #[error("construction work budget exceeded")]
    WorkBudget,
    /// An expression whose text is above the limit of [`to_string`](crate::to_string).
    #[error("the regular expression has {len} bytes, more than {max_len}")]
    TooLong {
        /// The number of bytes of the text, as in [`text_len`](Regex::text_len).
        len: u64,
        /// The limit.
        max_len: u64,
    },
}

/// The states to eliminate first.
#[derive(Clone, Copy, Debug)]
enum Order {
    /// Those with the least weight.
    Weight,
    /// Those with the least weight after multiplying it by a random number from 1 to 2.
    Random { seed: u64 },
}

/// The states in the order of their elimination.
#[derive(Debug)]
struct Queue {
    rng: Option<Xoshiro256PlusPlus>,
    /// The weight of each state that is still there.
    weights: Vec<Option<i128>>,
    waiting: BTreeSet<(i128, State)>,
}

impl Queue {
    fn new(order: Order, num_states: usize) -> Queue {
        Queue {
            rng: match order {
                Order::Weight => None,
                Order::Random { seed } => Some(Xoshiro256PlusPlus::seed_from_u64(seed)),
            },
            weights: vec![None; num_states],
            waiting: BTreeSet::new(),
        }
    }

    /// Puts `state` where its present weight belongs.
    fn insert(&mut self, state: State, weight: i128) {
        let factor = self
            .rng
            .as_mut()
            .map_or(1, |rng| rng.random_range(RANDOM_SCALE..2 * RANDOM_SCALE));

        let weight = factor * weight;

        if let Some(old) = self.weights[state].replace(weight) {
            self.waiting.remove(&(old, state));
        }

        self.waiting.insert((weight, state));
    }

    fn pop(&mut self) -> Option<State> {
        self.waiting.pop_first().map(|(_, state)| state)
    }
}

/// The useful states of an automaton with at most one edge from one state to another.
///
/// Two states are added at the end. The source has edges over the empty word to the initial states, and the final
/// states have such edges to the sink.
#[derive(Clone, Debug)]
struct LabelledAutomaton {
    /// The labels of the edges from each state, by their targets.
    outgoing: Vec<BTreeMap<State, ExprId>>,
    /// The other states with an edge to each state.
    incoming: Vec<BTreeSet<State>>,
}

impl LabelledAutomaton {
    /// `chars_of` gives the characters of a key that is not `EPSILON`.
    fn new<K: Key>(
        automaton: &Automaton<K>,
        builder: &mut Builder,
        chars_of: &mut impl FnMut(K) -> Result<CharRange, ToRegexError>,
    ) -> Result<LabelledAutomaton, ToRegexError> {
        let renaming =
            Renaming::keeping(&automaton.useful_marks(&automaton.initial, &automaton.finals));
        let num_states = renaming.num_new_states();

        let mut labelled = LabelledAutomaton {
            outgoing: vec![BTreeMap::new(); num_states + 2],
            incoming: vec![BTreeSet::new(); num_states + 2],
        };
        let mut moves: Vec<(State, Option<CharRange>)> = Vec::new();

        for (old, state) in &renaming {
            for entry in &automaton.delta[old] {
                let mut targets = entry
                    .targets()
                    .iter()
                    .filter_map(|&target| renaming.get(target))
                    .peekable();

                if targets.peek().is_some() {
                    let key = entry.key();
                    let is_epsilon = key.first_symbol().is_epsilon();
                    let chars = (!is_epsilon).then(|| chars_of(key)).transpose()?;
                    moves.extend(targets.map(|target| (target, chars)));
                }
            }

            moves.sort_unstable_by_key(|&(target, _)| target);

            for run in moves.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
                let ranges = run
                    .iter()
                    .filter_map(|&(_, chars)| chars)
                    .collect::<Vec<_>>();

                let has_epsilon = ranges.len() < run.len();

                let mut label = if ranges.is_empty() {
                    ExprId::EPSILON
                } else {
                    builder.chars(ranges)?
                };

                if has_epsilon {
                    label = builder.alternate(label, ExprId::EPSILON)?;
                }

                labelled.connect(state, label, run[0].0);
            }

            moves.clear();

            if automaton.initial.contains(old) {
                labelled.connect(labelled.source(), ExprId::EPSILON, state);
            }

            if automaton.finals.contains(old) {
                labelled.connect(state, ExprId::EPSILON, labelled.sink());
            }
        }

        Ok(labelled)
    }

    fn num_states(&self) -> usize {
        self.outgoing.len() - 2
    }

    fn source(&self) -> State {
        State::from_index(self.num_states())
    }

    fn sink(&self) -> State {
        State::from_index(self.num_states() + 1)
    }

    /// Sets the label of the edge from `source` to `target`.
    fn connect(&mut self, source: State, label: ExprId, target: State) {
        self.outgoing[source].insert(target, label);

        if source != target {
            self.incoming[target].insert(source);
        }
    }

    /// The expression of the automaton, the label of the edge that is left when only the source and the sink are.
    /// Nothing if the automaton accepts nothing.
    fn eliminate_states(
        mut self,
        order: Order,
        builder: &mut Builder,
    ) -> Result<Option<ExprId>, ToRegexError> {
        let source = self.source();
        let mut queue = Queue::new(order, self.num_states());

        for state in State::first(self.num_states()) {
            queue.insert(state, self.weight(state, &builder.tree));
        }

        while let Some(state) = queue.pop() {
            let mut neighbours = self.bypass(state, builder)?;
            neighbours.retain(|&neighbour| neighbour < source);

            for neighbour in neighbours {
                queue.insert(neighbour, self.weight(neighbour, &builder.tree));
            }
        }

        Ok(self.outgoing[source].values().next().copied())
    }

    /// How much longer the labels get when `state` is eliminated, as in the heuristic of Delgado and Morais.
    fn weight(&self, state: State, tree: &ExprTree) -> i128 {
        let len = |label: &ExprId| i128::from(tree.node(*label).text_len);
        let incoming = &self.incoming[state];
        let outgoing = &self.outgoing[state];

        let loop_len = outgoing.get(&state).map_or(0, len);
        let in_len = incoming
            .iter()
            .map(|&source| len(&self.outgoing[source][&state]))
            .sum::<i128>();

        let out_len = outgoing.values().map(len).sum::<i128>() - loop_len;

        let num_in = incoming.len() as i128;
        let num_out = (outgoing.len() - usize::from(outgoing.contains_key(&state))) as i128;

        in_len * (num_out - 1) + out_len * (num_in - 1) + loop_len * (num_in * num_out - 1)
    }

    /// Replaces every pair of an edge to `state` and an edge from it by an edge with both labels and the star of the
    /// loop at `state` between them. Returns the states at the other ends of these edges.
    fn bypass(
        &mut self,
        state: State,
        builder: &mut Builder,
    ) -> Result<BTreeSet<State>, ToRegexError> {
        let mut outgoing = mem::take(&mut self.outgoing[state]);
        let incoming = mem::take(&mut self.incoming[state]);

        if let Some(own_loop) = outgoing.remove(&state) {
            let own_loop = builder.repeat(own_loop, Count::STAR)?;

            for label in outgoing.values_mut() {
                *label = builder.concat(own_loop, *label)?;
            }
        }

        for &source in &incoming {
            let prefix = self.outgoing[source]
                .remove(&state)
                .expect("each incoming edge is an outgoing one of its source");

            for (&target, &suffix) in &outgoing {
                builder.charge()?;
                let mut label = builder.concat(prefix, suffix)?;

                if let Some(&other) = self.outgoing[source].get(&target) {
                    label = builder.alternate(other, label)?;
                }

                self.connect(source, label, target);
            }
        }

        for &target in outgoing.keys() {
            self.incoming[target].remove(&state);
        }

        let mut neighbours = incoming;
        neighbours.extend(outgoing.into_keys());

        Ok(neighbours)
    }
}

/// A regular expression made of an automaton.
///
/// It is printed in the RE2 syntax, which [`RegexProgram`](crate::RegexProgram) reads. The empty word is `()`, and the
/// empty language is `[^\s\S]`.
///
/// The text can be much longer than the memory that the expression takes, since equal parts are stored once. Even a
/// small automaton can have a text that does not fit into the memory. The method `to_string` has no limit, so ask for
/// the length by [`text_len`](Regex::text_len) before it, or call the function [`to_string`](crate::to_string), which
/// has one. To print the expression into a file by [`write!`] takes no memory for the text.
#[derive(Clone, Debug)]
pub struct Regex {
    tree: ExprTree,
    /// Nothing for the empty language.
    root: Option<ExprId>,
}

impl Regex {
    /// A regular expression for the language of `automaton`.
    ///
    /// `char_of` gives the character of a symbol. It is called once for each symbol on an accepting run. Transitions
    /// under [`EPSILON`](Symbol::EPSILON) read nothing. If the symbols are code points, [`TryFrom`] does the same
    /// without `char_of`.
    ///
    /// ```
    /// use mata_regex::writer::{Regex, ToRegexError, code_point};
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, 0_u32, 1), (1, 1, 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// // The symbols are the numbers of the letters.
    /// let regex = Regex::from_nfa(&nfa, |symbol| code_point(symbol.value() + 97))?;
    /// assert_eq!(regex.to_string(), "ab*");
    /// assert_eq!(
    ///     regex.smtlib()?.to_string(),
    ///     r#"(re.++ (str.to_re "a") (re.* (str.to_re "b")))"#
    /// );
    /// # Ok::<(), ToRegexError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An error of `char_of`, or [`WorkBudget`](ToRegexError::WorkBudget) if the expression gets too large.
    pub fn from_nfa(
        automaton: &Nfa,
        char_of: impl FnMut(Symbol) -> Result<char, ToRegexError>,
    ) -> Result<Regex, ToRegexError> {
        Regex::over(automaton, &mut chars_of_symbols(char_of))
    }

    /// A short regular expression for the language of `automaton`.
    ///
    /// The states are eliminated in many orders, and the shortest expression is taken. For a small automaton, those of a
    /// reduced one, of the minimal deterministic one and of one whose reverse is minimal are eliminated too, since it
    /// depends on the language which of them has the shortest expression. One is left out if it has too many states.
    ///
    /// # Errors
    ///
    /// The errors of [`from_nfa`](Regex::from_nfa). Its expression is the result if none is shorter or if the short
    /// ones need too much work.
    pub fn short_from_nfa(
        automaton: &Nfa,
        char_of: impl FnMut(Symbol) -> Result<char, ToRegexError>,
    ) -> Result<Regex, ToRegexError> {
        let equivalents = iter::once_with(|| equivalents_of(automaton)).flatten();
        Regex::short_over(automaton, equivalents, &mut chars_of_symbols(char_of))
    }

    /// A short regular expression for the language of `automaton`, whose symbols are code points.
    ///
    /// It is found as [`short_from_nfa`](Regex::short_from_nfa) finds it.
    ///
    /// # Errors
    ///
    /// The errors of the conversion by [`TryFrom`]. Its expression is the result if none is shorter or if the short
    /// ones need too much work.
    pub fn short_from_interval_nfa(automaton: &IntervalNfa) -> Result<Regex, ToRegexError> {
        let equivalents = iter::once_with(|| interval_equivalents_of(automaton)).flatten();
        Regex::short_over(automaton, equivalents, &mut code_points)
    }

    fn over<K: Key>(
        automaton: &Automaton<K>,
        chars_of: &mut impl FnMut(K) -> Result<CharRange, ToRegexError>,
    ) -> Result<Regex, ToRegexError> {
        let mut builder = Builder::new(Style::Fast);
        let root = LabelledAutomaton::new(automaton, &mut builder, chars_of)?
            .eliminate_states(Order::Weight, &mut builder)?;

        Ok(Regex {
            tree: builder.tree,
            root,
        })
    }

    fn short_over<K: Key>(
        automaton: &Automaton<K>,
        equivalents: impl IntoIterator<Item: Borrow<Automaton<K>>>,
        chars_of: &mut impl FnMut(K) -> Result<CharRange, ToRegexError>,
    ) -> Result<Regex, ToRegexError> {
        let regex = Regex::over(automaton, chars_of)?;

        if regex.root.is_none() {
            return Ok(regex);
        }

        let mut builder = Builder::new(Style::Polished);

        let root = match short_expr(automaton, equivalents, &mut builder, chars_of) {
            Err(ToRegexError::WorkBudget) => None,
            result => result?,
        };

        let short = Regex {
            tree: builder.tree,
            root,
        };

        Ok(if root.is_some() && short.text_len() <= regex.text_len() {
            short
        } else {
            regex
        })
    }

    /// The number of bytes of the printed expression, or the largest number if there are more.
    #[must_use]
    pub fn text_len(&self) -> u64 {
        self.root.map_or(EMPTY_LANGUAGE.len() as u64, |root| {
            self.tree.node(root).text_len
        })
    }

    /// The expression to print as a term of the SMT-LIB theory of strings.
    ///
    /// # Errors
    ///
    /// [`NotInSmtLib`](ToRegexError::NotInSmtLib) if the expression has a character above U+2FFFF.
    pub fn smtlib(&self) -> Result<SmtLib<'_>, ToRegexError> {
        if self.tree.max_char() > Some(MAX_SMTLIB_CHAR) {
            Err(ToRegexError::NotInSmtLib)
        } else {
            Ok(SmtLib(self))
        }
    }
}

/// A regular expression for the language of an automaton whose symbols are code points.
///
/// Transitions under [`EPSILON`](Symbol::EPSILON) read nothing.
///
/// ```
/// use mata_core::Nfa;
/// use mata_regex::writer::{Regex, ToRegexError};
///
/// let nfa = Nfa::from_word(b"ab");
/// assert_eq!(Regex::try_from(&nfa)?.to_string(), "ab");
/// # Ok::<(), ToRegexError>(())
/// ```
///
/// # Errors
///
/// [`NotAChar`](ToRegexError::NotAChar) for a symbol on an accepting run that is no code point, or
/// [`WorkBudget`](ToRegexError::WorkBudget) if the expression gets too large.
impl TryFrom<&Nfa> for Regex {
    type Error = ToRegexError;

    fn try_from(automaton: &Nfa) -> Result<Regex, ToRegexError> {
        Regex::from_nfa(automaton, code_point)
    }
}

/// A regular expression for the language of an automaton over intervals of code points.
///
/// Transitions under [`EPSILON`](Symbol::EPSILON) read nothing.
///
/// ```
/// use mata_core::{Interval, IntervalNfa};
/// use mata_regex::writer::Regex;
///
/// let words = IntervalNfa::universal([Interval::new('a', 'z')?]);
/// assert_eq!(Regex::try_from(&words)?.to_string(), "[a-z]*");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`NotAChar`](ToRegexError::NotAChar) for the first symbol of an interval that is no code point, or
/// [`WorkBudget`](ToRegexError::WorkBudget) if the expression gets too large.
impl TryFrom<&IntervalNfa> for Regex {
    type Error = ToRegexError;

    fn try_from(automaton: &IntervalNfa) -> Result<Regex, ToRegexError> {
        Regex::over(automaton, &mut code_points)
    }
}

/// Prints a [`Regex`] as a term of the SMT-LIB theory of strings, such as `(re.* (str.to_re "a"))`.
#[derive(Clone, Copy, Debug)]
pub struct SmtLib<'a>(&'a Regex);

/// The character whose code point is the number of `symbol`.
///
/// # Errors
///
/// [`NotAChar`](ToRegexError::NotAChar) if there is no such character.
pub fn code_point(symbol: impl Into<Symbol>) -> Result<char, ToRegexError> {
    let symbol = symbol.into();
    char::try_from(symbol).map_err(|_| ToRegexError::NotAChar { symbol })
}

/// The character that `name`, the name of `symbol`, consists of.
///
/// # Errors
///
/// [`LongName`](ToRegexError::LongName) if the name has no or several characters.
#[doc(hidden)]
pub fn named_char(symbol: Symbol, name: &str) -> Result<char, ToRegexError> {
    let mut chars = name.chars();

    match (chars.next(), chars.next()) {
        (Some(char), None) => Ok(char),
        _ => Err(ToRegexError::LongName {
            symbol,
            name: name.to_owned(),
        }),
    }
}

/// The first of the shortest expressions for `automaton`, nothing if there are none.
fn short_expr<K: Key>(
    automaton: &Automaton<K>,
    equivalents: impl IntoIterator<Item: Borrow<Automaton<K>>>,
    builder: &mut Builder,
    chars_of: &mut impl FnMut(K) -> Result<CharRange, ToRegexError>,
) -> Result<Option<ExprId>, ToRegexError> {
    let mut automata = vec![LabelledAutomaton::new(automaton, builder, chars_of)?];

    if automata[0].num_states() <= MAX_STATES_OF_EQUIVALENTS {
        for equivalent in equivalents {
            automata.push(LabelledAutomaton::new(
                equivalent.borrow(),
                builder,
                chars_of,
            )?);
        }
    }

    let seeds = 1..=NUM_RANDOM_ORDERS;
    let orders = iter::once(Order::Weight).chain(seeds.map(|seed| Order::Random { seed }));

    let roots = orders
        .flat_map(|order| automata.iter().map(move |automaton| (automaton, order)))
        .map(|(automaton, order)| automaton.clone().eliminate_states(order, builder))
        .collect::<Result<Vec<Option<ExprId>>, _>>()?;

    Ok(roots
        .into_iter()
        .flatten()
        .min_by_key(|&root| builder.tree.node(root).text_len))
}

/// A reduced automaton, the minimal deterministic one and one whose reverse is minimal, all of the language of
/// `automaton`.
fn equivalents_of(automaton: &Nfa) -> impl Iterator<Item = Nfa> + use<> {
    let mut nfa = automaton.to_trimmed().into_owned();
    nfa.remove_epsilon(Symbol::EPSILON);

    let (reduced, _) = nfa.reduce_by_simulation(Direction::Forward);
    let limits = Limits::new().max_states(4 * nfa.num_states() + 16);
    let minimal = nfa.minimize_within(&limits).ok();
    let backwards_minimal = nfa.reverted().minimize_within(&limits).ok();

    iter::once(reduced)
        .chain(minimal)
        .chain(backwards_minimal.map(|nfa| nfa.reverted()))
}

/// The automata of [`equivalents_of`] for an automaton over intervals.
fn interval_equivalents_of(automaton: &IntervalNfa) -> impl Iterator<Item = IntervalNfa> + use<> {
    // For these automata, the number of a class is as good as its symbols.
    let intervals = automaton.delta.used_keys().iter().copied();
    let partition = intervals.collect::<AlphabetPartition>();

    equivalents_of(&partition.to_nfa(automaton)).map(move |equivalent| {
        let equivalent = partition.from_nfa(&equivalent);
        equivalent.expect("the algorithms add no symbols")
    })
}

/// The ranges with only the character of a symbol. They are remembered, since a name can take long to look up.
fn chars_of_symbols(
    mut char_of: impl FnMut(Symbol) -> Result<char, ToRegexError>,
) -> impl FnMut(Symbol) -> Result<CharRange, ToRegexError> {
    let mut known = FxHashMap::default();

    move |symbol| match known.entry(symbol) {
        Entry::Occupied(entry) => Ok(*entry.get()),
        Entry::Vacant(entry) => {
            let char = char_of(symbol)?;
            Ok(*entry.insert(CharRange::from(char..=char)))
        }
    }
}

/// The characters whose code points are the symbols of `interval`.
fn code_points(interval: Interval) -> Result<CharRange, ToRegexError> {
    const NO_CHARS: [(u32, u32); 2] = [(0xD800, 0xDFFF), (0x11_0000, u32::MAX - 1)];

    let no_chars = NO_CHARS
        .map(|(start, end)| Interval::between(Symbol::new(start), Symbol::new(end)))
        .into_iter()
        .find_map(|range| range.intersection(interval));

    if let Some(range) = no_chars {
        return Err(ToRegexError::NotAChar {
            symbol: range.start(),
        });
    }

    Ok(CharRange::from(
        code_point(interval.start())?..=code_point(interval.end())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    impl LabelledAutomaton {
        fn labels_len(&self, tree: &ExprTree) -> i128 {
            let labels = self.outgoing.iter().flat_map(BTreeMap::values);

            labels
                .map(|label| i128::from(tree.node(*label).text_len))
                .sum()
        }
    }

    /// Without a loop and without edges between the neighbours, the weight is exact.
    #[test]
    fn exact_weight() {
        let mut builder = Builder::new(Style::Fast);
        let mut labelled = LabelledAutomaton {
            outgoing: vec![BTreeMap::new(); 8],
            incoming: vec![BTreeSet::new(); 8],
        };
        let states = State::first(6).collect::<Vec<_>>();
        let edges = [
            (1, 0, "a"),
            (2, 0, "bc"),
            (0, 3, "d"),
            (0, 4, "e"),
            (0, 5, "fg"),
        ];

        for (source, target, word) in edges {
            let label = word.chars().fold(ExprId::EPSILON, |label, c| {
                let letter = builder.chars(vec![(c..=c).into()]).unwrap();
                builder.concat(label, letter).unwrap()
            });

            labelled.connect(states[source], label, states[target]);
        }

        let old_len = labelled.labels_len(&builder.tree);
        let weight = labelled.weight(states[0], &builder.tree);
        labelled.bypass(states[0], &mut builder).unwrap();

        assert_eq!(labelled.labels_len(&builder.tree) - old_len, weight);
    }

    #[test]
    fn changed_weights() {
        let [first, second] = [0, 1].map(State::from_index);
        let mut queue = Queue::new(Order::Weight, 2);
        queue.insert(first, 1);
        queue.insert(second, 2);
        queue.insert(first, 3);

        assert_eq!(queue.pop(), Some(second));
        assert_eq!(queue.pop(), Some(first));
        assert_eq!(queue.pop(), None);
    }
}
