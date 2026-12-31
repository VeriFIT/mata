//! Reading and printing tree automata in the `.mata` format.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::fmt;
use std::ops::Range;

use mata_core::alphabet::{NameToSymbol, Numbers, SymbolToName};
use mata_core::nfa::{PrintError, write_number};
use mata_core::parser::{Keys, Named, NamedToken, ParseError, Sections, StateNames, quote_name};
use mata_core::{AlphabetError, State, Symbol};
use rustc_hash::FxHashMap;

use crate::{Label, RankError, Rule, TreeAutomaton};

/// The two kinds of automata in the `.mata` format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeFormat {
    /// A tree automaton in a section of the type `TA-explicit`.
    Automaton,
    /// A tree transducer in a section of the type `TT-explicit`.
    Transducer,
}

impl TreeFormat {
    /// The start of the type of a section.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            TreeFormat::Automaton => "TA",
            TreeFormat::Transducer => "TT",
        }
    }
}

/// Prints the [`name`](TreeFormat::name).
impl fmt::Display for TreeFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Error from reading a tree automaton or a transducer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TreeParseError {
    /// The text is not a list of sections, or it has too many states.
    #[error(transparent)]
    Parse(#[from] ParseError),
    /// A text that has to be one automaton but has another number of sections.
    #[error("{format} parser expects exactly one @{format}-explicit section")]
    SectionCount {
        /// The format.
        format: TreeFormat,
        /// The number of sections.
        num_sections: usize,
    },
    /// A section of another type.
    #[error("{format} parser expects @{format}-explicit, got @{kind}")]
    WrongKind {
        /// The format.
        format: TreeFormat,
        /// The type.
        kind: String,
    },
    /// A key that the format does not have.
    #[error("unsupported {format} directive %{key}")]
    UnknownKey {
        /// The format.
        format: TreeFormat,
        /// The key.
        key: String,
    },
    /// The key `%Alphabet-auto` with a value.
    #[error("%Alphabet-auto does not take values in @{format}-explicit")]
    AlphabetValues {
        /// The format.
        format: TreeFormat,
    },
    /// A line that is not a rule.
    #[error("{format} transition {line}: {problem}")]
    MalformedRule {
        /// The format.
        format: TreeFormat,
        /// The position of the line among those of the body, from 0 on.
        line: usize,
        /// What is wrong.
        problem: &'static str,
    },
    /// A symbol with two ranks.
    #[error(transparent)]
    Rank(#[from] RankError),
    /// The alphabet has no symbol for a name.
    #[error(transparent)]
    Alphabet(#[from] AlphabetError),
}

/// The names on a line with a rule.
struct RuleParts<'t> {
    read: &'t str,
    children: Vec<&'t str>,
    written: Option<&'t str>,
    target: &'t str,
}

impl<'t> RuleParts<'t> {
    /// Finds the names in a line that is split at the signs, or says what is wrong with it.
    fn new(
        tokens: &'t [NamedToken<'t>],
        format: TreeFormat,
    ) -> Result<RuleParts<'t>, &'static str> {
        const ARROW: NamedToken<'_> = NamedToken::Plain("->");
        const COMMA: NamedToken<'_> = NamedToken::Plain(",");

        let malformed = match format {
            TreeFormat::Automaton => "expected symbol(child,...) -> target",
            TreeFormat::Transducer => "expected input(child,...) -> output : target",
        };

        let is_sign = |token: &NamedToken<'_>| match token {
            NamedToken::Plain("(" | ")" | "&" | "|" | "!" | "->") => true,
            NamedToken::Plain(":") => format == TreeFormat::Transducer,
            _ => false,
        };

        let name_of = |token: &'t NamedToken<'t>| match token.name() {
            "" => Err("empty name"),
            _ if is_sign(token) => Err("a sign needs quotes to be a name"),
            name => Ok(name),
        };

        let arrow = tokens.iter().position(|token| *token == ARROW);
        let arrow = arrow.ok_or(malformed)?;
        let left = &tokens[..arrow];
        let right = &tokens[arrow + 1..];

        let (written, target) = match (format, right) {
            (TreeFormat::Automaton, [target]) => (None, target),
            (TreeFormat::Transducer, [written, NamedToken::Plain(":"), target]) => {
                (Some(written), target)
            }
            _ => return Err(malformed),
        };

        let (read, children) = match left {
            [read] => (read, Vec::new()),
            [
                read,
                NamedToken::Plain("("),
                children @ ..,
                NamedToken::Plain(")"),
            ] => {
                let children = children
                    .split(|token| *token == COMMA)
                    .map(|child| match child {
                        [child] => name_of(child),
                        _ => Err("expected one child state between commas"),
                    });

                (read, children.collect::<Result<_, _>>()?)
            }
            _ => return Err(malformed),
        };

        Ok(RuleParts {
            read: name_of(read)?,
            children,
            written: written.map(name_of).transpose()?,
            target: name_of(target)?,
        })
    }
}

/// Builds a tree automaton from the parts of a section whose tokens are split already.
#[derive(Debug)]
pub struct TreeBuilder<'a, A: ?Sized, L: Label = Symbol> {
    automaton: TreeAutomaton<L>,
    names: StateNames,
    alphabet: &'a mut A,
    num_lines: usize,
    /// The children of the last rule.
    children: Vec<State>,
}

impl<'a, A: NameToSymbol + ?Sized, L: Label> TreeBuilder<'a, A, L> {
    /// Starts an automaton with the final states of a section with the type `kind` and the keys `keys`.
    ///
    /// The states in `names` keep their numbers, and the names of the symbols are translated by `alphabet`.
    ///
    /// # Errors
    ///
    /// A [`TreeParseError`] if the type or a key is wrong or if there are too many states.
    pub fn new(
        kind: &str,
        keys: &Keys<'_>,
        names: StateNames,
        alphabet: &'a mut A,
    ) -> Result<TreeBuilder<'a, A, L>, TreeParseError> {
        let format = L::FORMAT;

        if kind.strip_suffix("-explicit") != Some(format.name()) {
            return Err(TreeParseError::WrongKind {
                format,
                kind: kind.to_owned(),
            });
        }

        for (&key, values) in keys {
            match key {
                "Alphabet-auto" if !values.is_empty() => {
                    return Err(TreeParseError::AlphabetValues { format });
                }
                "Alphabet-auto" | "Final" => {}
                "Initial" if format == TreeFormat::Transducer => {}
                _ => {
                    return Err(TreeParseError::UnknownKey {
                        format,
                        key: key.to_owned(),
                    });
                }
            }
        }

        let mut builder = TreeBuilder {
            automaton: TreeAutomaton::new(),
            names: names.with_lowest_numbers(),
            alphabet,
            num_lines: 0,
            children: Vec::new(),
        };

        // The initial states have no meaning, but they get their numbers first.
        for name in keys.get("Initial").into_iter().flatten() {
            builder.names.state(name)?;
        }

        for name in keys.get("Final").into_iter().flatten() {
            let state = builder.names.state(name)?;
            builder.automaton.insert_final(state);
        }

        Ok(builder)
    }

    /// Adds the rule on the next line of the body.
    ///
    /// A token without quotes can be several names with the signs between them, such as `q1,q2`.
    ///
    /// # Errors
    ///
    /// A [`TreeParseError`] if the line is not a rule, if a symbol has two ranks or none in the alphabet, or if there
    /// are too many states.
    pub fn add_rule<'t>(
        &mut self,
        tokens: impl IntoIterator<Item = NamedToken<'t>>,
    ) -> Result<(), TreeParseError> {
        let line = self.num_lines;
        self.num_lines += 1;

        let format = L::FORMAT;
        let tokens = split(tokens, format);
        let parts =
            RuleParts::new(&tokens, format).map_err(|problem| TreeParseError::MalformedRule {
                format,
                line,
                problem,
            })?;

        self.children.clear();

        for name in parts.children {
            self.children.push(self.names.state(name)?);
        }

        let read = self.alphabet.symbol_of(parts.read)?;
        let written = match parts.written {
            Some(name) => self.alphabet.symbol_of(name)?,
            None => read,
        };

        let target = self.names.state(parts.target)?;

        self.automaton.insert(Rule::new(
            L::from_symbols(read, written),
            &self.children,
            target,
        ))?;

        Ok(())
    }

    /// The automaton with the parts added so far.
    pub fn build(mut self) -> Named<TreeAutomaton<L>> {
        // The initial states of a transducer can be in no rule.
        self.automaton.reserve_states(self.names.num_states());

        Named {
            automaton: self.automaton,
            names: self.names,
        }
    }
}

/// Reads tree automata and transducers from a text in the `.mata` format.
///
/// The sections are of the type `TA-explicit` or `TT-explicit`. The final states are the values of the key `%Final`,
/// and each line of the body is a rule.
///
/// ```text
/// @TA-explicit          # a tree automaton
/// %Final q1
/// a -> q0
/// f(q0, q0) -> q1
///
/// @TT-explicit          # a transducer
/// %Final q1
/// a -> b : q0           # reads a and writes b
/// f(q0, q0) -> g : q1
/// ```
///
/// The final states get the first numbers, then the others in the order of the text.
///
/// ```
/// use mata_tree::{TreeParseError, TreeReader};
/// use mata_core::{Alphabet, State, Symbol};
///
/// let text = "@TA-explicit\n%Final root\na -> leaf\nf(leaf, leaf) -> root\n";
/// let mut alphabet = Alphabet::new();
/// let mut read = TreeReader::new().with_names(&[("leaf", State::from(0))]).read::<Symbol>(text, &mut alphabet)?;
///
/// assert_eq!(read.automaton.num_rules(), 2);
/// assert_eq!(read.automaton.finals(), &[State::from(1)].into());
/// assert_eq!(read.names.state("root")?, State::from(1));
/// # Ok::<(), TreeParseError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeReader<'n> {
    names: &'n [(&'n str, State)],
}

impl<'n> TreeReader<'n> {
    /// A reader that gives all states new numbers.
    #[must_use]
    pub const fn new() -> TreeReader<'n> {
        TreeReader { names: &[] }
    }

    /// Sets the states with these names. The states with other names get the lowest numbers that are left.
    #[must_use]
    pub const fn with_names(mut self, names: &'n [(&'n str, State)]) -> TreeReader<'n> {
        self.names = names;
        self
    }

    /// Reads the only automaton in `text`. The names of its symbols are translated by `alphabet`.
    ///
    /// # Errors
    ///
    /// A [`TreeParseError`] if `text` is not a single automaton with labels of the type `L`, is malformed, or if the
    /// alphabet has no symbol for a name.
    pub fn read<L: Label>(
        &self,
        text: impl AsRef<str>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Named<TreeAutomaton<L>>, TreeParseError> {
        let text = text.as_ref();
        let sections = Sections::new(text).collect::<Result<Vec<_>, _>>()?;

        let [section] = &*sections else {
            return Err(TreeParseError::SectionCount {
                format: L::FORMAT,
                num_sections: sections.len(),
            });
        };

        let names = StateNames::with_max_number(self.names.iter().copied(), text.len() / 4);
        let mut builder = TreeBuilder::new(section.kind, &section.keys, names, alphabet)?;

        for line in section.lines() {
            builder.add_rule(line.iter().map(|&token| token.into()))?;
        }

        Ok(builder.build())
    }
}

impl<L: Label> TreeAutomaton<L> {
    /// Reads the only automaton in `text`, which is in the `.mata` format. The names of its symbols are translated by
    /// `alphabet`.
    ///
    /// [`TreeReader`] describes the format and gives the names of the states.
    ///
    /// Automata that are compared or combined have to be read with the same alphabet, since the first name is the
    /// symbol 0 in every new one. A name of digits is the symbol with this number.
    ///
    /// ```
    /// use mata_core::Alphabet;
    /// use mata_tree::{Ta, Tree, TreeParseError};
    ///
    /// // Lists of any length, and those of an even length.
    /// let mut alphabet = Alphabet::new();
    /// let text = "@TA-explicit\n%Final list\nnil -> list\ncons(list) -> list\n";
    /// let all = Ta::parse(text, &mut alphabet)?;
    /// let text = "@TA-explicit\n%Final even\nnil -> even\ncons(even) -> odd\ncons(odd) -> even\n";
    /// let even = Ta::parse(text, &mut alphabet)?;
    /// assert!(even.is_included_in(&all));
    ///
    /// let [nil, cons] = ["nil", "cons"].map(|name| alphabet.symbol(name).unwrap());
    /// let list = Tree::new(cons, [Tree::leaf(nil)]);
    /// assert!(all.accepts(&list));
    /// assert!(!even.accepts(&list));
    /// # Ok::<(), TreeParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`TreeParseError`] if `text` is not a single automaton with labels of the type `L`, is malformed, or if the
    /// alphabet has no symbol for a name.
    pub fn parse(
        text: impl AsRef<str>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<TreeAutomaton<L>, TreeParseError> {
        TreeReader::new()
            .read(text, alphabet)
            .map(|read| read.automaton)
    }
}

/// Splits the tokens at the signs in them, which become tokens too. A comma is a sign only between parentheses.
fn split<'t>(
    tokens: impl IntoIterator<Item = NamedToken<'t>>,
    format: TreeFormat,
) -> Vec<NamedToken<'t>> {
    // Most rules have no more pieces.
    let mut pieces = Vec::with_capacity(16);
    let mut is_in_parentheses = false;

    for token in tokens {
        let NamedToken::Plain(mut rest) = token else {
            pieces.push(token);
            continue;
        };

        match rest {
            "(" => is_in_parentheses = true,
            ")" => is_in_parentheses = false,
            _ => {}
        }

        while let Some(sign) = find_sign(rest, format, is_in_parentheses) {
            if sign.start > 0 {
                pieces.push(NamedToken::Plain(&rest[..sign.start]));
            }

            pieces.push(NamedToken::Plain(&rest[sign.clone()]));
            rest = &rest[sign.end..];
        }

        if !rest.is_empty() {
            pieces.push(NamedToken::Plain(rest));
        }
    }

    pieces
}

/// Where the first sign in `text` stands that ends a name without white space.
#[inline]
fn find_sign(text: &str, format: TreeFormat, is_in_parentheses: bool) -> Option<Range<usize>> {
    let bytes = text.as_bytes();

    (0..bytes.len()).find_map(|start| match bytes[start] {
        b'-' if bytes.get(start + 1) == Some(&b'>') => Some(start..start + 2),
        b':' if format == TreeFormat::Transducer => Some(start..start + 1),
        b',' if is_in_parentheses => Some(start..start + 1),
        _ => None,
    })
}

/// The names of symbols as tokens, each of which is asked for once.
struct SymbolTexts<'a, N: ?Sized> {
    names: &'a N,
    texts: FxHashMap<Symbol, Cow<'a, str>>,
}

impl<N: SymbolToName + ?Sized> SymbolTexts<'_, N> {
    fn get(&mut self, symbol: Symbol) -> Result<&str, AlphabetError> {
        Ok(match self.texts.entry(symbol) {
            Entry::Occupied(text) => text.into_mut(),
            Entry::Vacant(place) => place.insert(text_of(symbol, self.names)?),
        })
    }
}

impl<L: Label> TreeAutomaton<L> {
    /// Writes the automaton in the `.mata` format, where the state 5 is called `q5` and the names of the symbols come
    /// from `names`. The rules are sorted by their targets. A state without rules that is not final is left out.
    ///
    /// ```
    /// use mata_tree::{Rule, Ta};
    /// use mata_core::{Alphabet, State};
    ///
    /// let mut alphabet = Alphabet::new();
    /// let [cons, nil] = ["cons", "nil"].map(|name| alphabet.insert_name(name).unwrap());
    /// let q = State::from(0);
    ///
    /// let mut automaton = Ta::new();
    /// automaton.insert(Rule::leaf(nil, q)).unwrap();
    /// automaton.insert(Rule::new(cons, &[q, q], q)).unwrap();
    /// automaton.insert_final(q);
    ///
    /// let mut text = String::new();
    /// automaton.write_mata(&alphabet, &mut text)?;
    /// assert_eq!(text, "@TA-explicit\n%Alphabet-auto\n%Final q0\nnil -> q0\ncons (q0,q0) -> q0\n");
    /// # Ok::<(), mata_core::nfa::PrintError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    pub fn write_mata(
        &self,
        names: &(impl SymbolToName + ?Sized),
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        write!(output, "@{}-explicit\n%Alphabet-auto\n", L::FORMAT)?;
        self.write_finals_and_rules(names, output)
    }

    fn write_finals_and_rules(
        &self,
        names: &(impl SymbolToName + ?Sized),
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        output.write_str("%Final")?;

        for state in self.finals() {
            output.write_char(' ')?;
            write_state(*state, output)?;
        }

        output.write_char('\n')?;

        let mut symbols = SymbolTexts {
            names,
            texts: FxHashMap::default(),
        };
        let by_target = self.rules_by_target();
        // The output gets whole lines, as it can be slow with many short pieces.
        let mut line = String::new();

        for &number in self.states().flat_map(|state| by_target.get(state.index())) {
            let rule = self.rules.get(number);
            line.clear();
            line.push_str(symbols.get(rule.label.read())?);

            for (index, &child) in rule.children.iter().enumerate() {
                if index == 0 {
                    line.push_str(" (");
                } else {
                    line.push(',');
                }

                write_state(child, &mut line)?;
            }

            if !rule.children.is_empty() {
                line.push(')');
            }

            line.push_str(" -> ");

            if L::FORMAT == TreeFormat::Transducer {
                line.push_str(symbols.get(rule.label.written())?);
                line.push_str(" : ");
            }

            write_state(rule.target, &mut line)?;
            line.push('\n');
            output.write_str(&line)?;
        }

        Ok(())
    }
}

/// Prints the automaton in the `.mata` format with the numbers of the symbols. Its key `%Alphabet-auto` is left out, as
/// the symbols have no names.
impl<L: Label> fmt::Display for TreeAutomaton<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "@{}-explicit", L::FORMAT)?;

        self.write_finals_and_rules(&Numbers, f)
            .map_err(|_| fmt::Error)
    }
}

fn write_state(state: State, output: &mut impl fmt::Write) -> fmt::Result {
    output.write_char('q')?;
    write_number(state.index(), output)
}

/// The name of `symbol` as a token, in quotes if the reader would split it without them.
fn text_of(
    symbol: Symbol,
    names: &(impl SymbolToName + ?Sized),
) -> Result<Cow<'_, str>, AlphabetError> {
    let name = names.name_of(symbol)?;
    let is_split = name.contains("->") || name.contains([',', ':']);

    Ok(match quote_name(&name) {
        Cow::Owned(quoted) => quoted.into(),
        Cow::Borrowed(plain) if is_split => format!("\"{plain}\"").into(),
        Cow::Borrowed(_) => name,
    })
}
