//! Printing automata in the DOT format of Graphviz.

use std::borrow::Cow;
use std::fmt::{self, Write};

use super::PrintError;
use super::text::{SymbolTexts, write_number};
use crate::alphabet::{EPSILON_NAME, LevelSymbolToName, SymbolToName};
use crate::parser::symbol_name;
use crate::{
    AlphabetError, Automaton, Interval, IntervalNfa, Key, Level, Levels, Nfa, State, Symbol,
};

/// How the transitions of an automaton are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DotOptions {
    /// Whether three or more symbols in a row are written as an interval, such as `[1-9]`.
    pub uses_intervals: bool,
    /// The number of bytes that a label is cut to, or `None` for no limit. A tooltip has the whole text of a label that
    /// was cut. Without any labels, the limit is 0.
    pub max_label_len: Option<usize>,
}

impl Nfa {
    /// Writes the automaton as a graph in the DOT format. The names of the symbols come from `names`.
    ///
    /// All transitions between two states are one edge.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::alphabet::Ascii;
    /// use mata_core::nfa::DotOptions;
    ///
    /// let mut dot = String::new();
    /// Nfa::from_word(b"a").write_dot(&Ascii, DotOptions::default(), &mut dot)?;
    /// assert!(dot.contains("0 -> 1 [label=\"a\"];"));
    /// # Ok::<(), mata_core::nfa::PrintError>(())
    /// ```
    pub fn write_dot(
        &self,
        names: &(impl SymbolToName + ?Sized),
        options: DotOptions,
        output: &mut impl Write,
    ) -> Result<(), PrintError> {
        write_graph(self, None, names, options, output)
    }
}

impl IntervalNfa {
    /// Writes the automaton as a graph in the DOT format. The names of the symbols come from `names`.
    ///
    /// All transitions between two states are one edge. Its label has the longest possible intervals, and two symbols
    /// in a row are written as `a,b` if the options say to use intervals, as for an automaton over symbols, and as
    /// `[a-b]` otherwise.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    pub fn write_dot(
        &self,
        names: &(impl SymbolToName + ?Sized),
        options: DotOptions,
        output: &mut impl Write,
    ) -> Result<(), PrintError> {
        let name_of = |symbol: Symbol, _| {
            if symbol.is_epsilon() {
                Ok(EPSILON_NAME.into())
            } else {
                names.name_of(symbol)
            }
        };

        write_interval_graph(self, None, Interval::with_next, name_of, options, output)
    }
}

/// Makes the labels of the edges.
struct Labels<'a, F> {
    name_of: F,
    uses_intervals: bool,
    texts: SymbolTexts<'a>,
}

impl<'a, F> Labels<'a, F>
where
    F: Fn(Symbol, Level) -> Result<Cow<'a, str>, AlphabetError>,
{
    fn new(name_of: F, options: DotOptions) -> Labels<'a, F> {
        Labels {
            name_of,
            uses_intervals: options.uses_intervals,
            texts: SymbolTexts::default(),
        }
    }

    /// The label for all symbols of `runs`, each from its first symbol to its last one.
    fn label(
        &mut self,
        runs: impl Iterator<Item = (Symbol, Symbol)>,
        level: Level,
    ) -> Result<String, AlphabetError> {
        let mut label = String::new();

        for (first, last) in runs {
            if !label.is_empty() {
                label.push(',');
            }

            if first == last {
                label.push_str(self.text(first, level)?);
            } else if self.uses_intervals && first.value() + 1 == last.value() {
                label.push_str(self.text(first, level)?);
                label.push(',');
                label.push_str(self.text(last, level)?);
            } else {
                label.push('[');
                label.push_str(self.text(first, level)?);
                label.push('-');
                label.push_str(self.text(last, level)?);
                label.push(']');
            }
        }

        Ok(label)
    }

    fn text(&mut self, symbol: Symbol, level: Level) -> Result<&str, AlphabetError> {
        self.texts
            .get(symbol, level, || (self.name_of)(symbol, level).map(escape))
    }
}

/// Writes `nfa` as a graph in the DOT format, with the levels of the states if it has `levels`. The labels have one
/// interval for two in a row if `join` does.
pub(crate) fn write_interval_graph<'a>(
    nfa: &IntervalNfa,
    levels: Option<&Levels>,
    join: impl Fn(Interval, Interval) -> Option<Interval>,
    name_of: impl Fn(Symbol, Level) -> Result<Cow<'a, str>, AlphabetError>,
    options: DotOptions,
    output: &mut impl Write,
) -> Result<(), PrintError> {
    let mut labels = Labels::new(name_of, options);
    let mut runs = Vec::<Interval>::new();

    let label = |moves: &[(State, Interval)], level| {
        runs.clear();

        for &(_, interval) in moves {
            if let Some(last) = runs.last_mut()
                && let Some(joined) = join(*last, interval)
            {
                *last = joined;
            } else {
                runs.push(interval);
            }
        }

        labels.label(runs.iter().map(|run| (run.start(), run.end())), level)
    };

    write_edges(nfa, levels, options, label, output)
}

/// Writes `nfa` as a graph in the DOT format, with the levels of the states if it has `levels`.
pub(crate) fn write_graph(
    nfa: &Nfa,
    levels: Option<&Levels>,
    names: &(impl LevelSymbolToName + ?Sized),
    options: DotOptions,
    output: &mut impl Write,
) -> Result<(), PrintError> {
    let mut labels = Labels::new(|symbol, level| symbol_name(symbol, level, names), options);
    let label = |moves: &[(State, Symbol)], level| {
        let is_next = |(_, symbol): &(State, Symbol), (_, next): &(State, Symbol)| {
            options.uses_intervals && symbol.value() + 1 == next.value()
        };
        let runs = moves.chunk_by(is_next);

        labels.label(runs.map(|run| (run[0].1, run[run.len() - 1].1)), level)
    };

    write_edges(nfa, levels, options, label, output)
}

/// Writes `automaton` as a graph with the labels that `label` gives for the transitions from a state on a level to one
/// target, which come with ascending keys.
fn write_edges<K: Key>(
    automaton: &Automaton<K>,
    levels: Option<&Levels>,
    options: DotOptions,
    mut label: impl FnMut(&[(State, K)], Level) -> Result<String, AlphabetError>,
    output: &mut impl Write,
) -> Result<(), PrintError> {
    output.write_str("digraph finiteAutomaton {\nnode [shape=circle];\n")?;

    let mut is_drawn = vec![false; automaton.num_states()];

    for &state in &automaton.finals {
        is_drawn[state] = true;
        write_number(state.index(), output)?;
        output.write_str(" [shape=doublecircle];\n")?;
    }

    let mut moves = Vec::new();

    for (source, post) in automaton.delta.posts().iter().enumerate() {
        let level = levels.map_or(Level::ZERO, |levels| {
            levels.level(State::from_index(source))
        });
        moves.clear();
        moves.extend(post.moves().map(|(key, target)| (target, key)));
        moves.sort_unstable();

        for edge in moves.chunk_by(|(target, _), (next, _)| target == next) {
            let (target, _) = edge[0];
            is_drawn[source] = true;
            is_drawn[target] = true;

            write_number(source, output)?;
            output.write_str(" -> ")?;
            write_number(target.index(), output)?;

            match options.max_label_len {
                Some(0) => {}
                max_len => write_label(&label(edge, level)?, max_len, output)?,
            }

            output.write_str(";\n")?;
        }
    }

    for state in automaton.states().filter(|state| !is_drawn[*state]) {
        write_number(state.index(), output)?;
        output.write_str(" [shape=circle];\n")?;
    }

    output.write_str("node [shape=none, label=\"\"];\n")?;

    if let Some(levels) = levels {
        output.write_str("forcelabels=true;\n")?;

        for (state, level) in levels.iter().enumerate() {
            writeln!(output, "{state} [label=\"{state}:{level}\"];")?;
        }
    }

    for &state in &automaton.initial {
        output.write_char('i')?;
        write_number(state.index(), output)?;
        output.write_str(" -> ")?;
        write_number(state.index(), output)?;
        output.write_str(";\n")?;
    }

    output.write_str("}\n")?;

    Ok(())
}

/// Writes the attributes of an edge, with a tooltip if the label is longer than `max_len` bytes.
fn write_label(label: &str, max_len: Option<usize>, output: &mut impl Write) -> fmt::Result {
    match max_len {
        Some(max_len) if label.len() > max_len => {
            let tooltip = label.replace('<', "&lt;").replace('>', "&gt;");
            write!(
                output,
                " [label=\"{}...\", tooltip=\"{tooltip}\"]",
                cut(label, max_len)
            )
        }
        _ => write!(output, " [label=\"{label}\"]"),
    }
}

/// Escapes `name` for a string in quotes.
fn escape(name: Cow<'_, str>) -> Cow<'_, str> {
    if name.contains(['"', '\\']) {
        name.replace('\\', "\\\\").replace('"', "\\\"").into()
    } else {
        name
    }
}

/// The longest start of `label` of at most `max_len` bytes that does not end within a character or an escape.
fn cut(label: &str, max_len: usize) -> &str {
    let label = &label[..label.floor_char_boundary(max_len)];
    let num_backslashes = label.len() - label.trim_end_matches('\\').len();

    &label[..label.len() - num_backslashes % 2]
}
