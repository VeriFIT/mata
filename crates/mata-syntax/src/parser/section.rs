//! The sections of the `.mata` format, and what their keys say about the names and the levels of states.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead};
use std::iter::FusedIterator;
use std::num::IntErrorKind;
use std::str::FromStr;

use mata_types::Level;
use rustc_hash::FxHashSet;

use super::formula::{Item, Recognized};
use super::lexer::{Line, Lines, is_space};
use super::{AutomatonKind, NamedToken, OperandKind, Operator, ParseError, Quotes, Token};

/// The schemes of symbols that are in the format but that no reader supports.
const UNSUPPORTED_SCHEMES: [&str; 3] = ["bits", "numbers", "utf-8"];

/// The number of levels of a transducer whose text does not give it.
pub(super) const DEFAULT_NUM_LEVELS: usize = 2;

/// How names of one kind are recognized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NamingScheme {
    /// Any name that is of no other kind.
    Auto,
    /// Names that start with a marker, `q` for states, `n` for nodes and `a` for symbols. This is the default.
    #[default]
    Marked,
    /// Listed names.
    Enumerated,
    /// Characters. No name is recognized this way yet.
    Chars,
    /// Characters in UTF-8. No name is recognized this way yet.
    Utf8,
}

/// Reads the scheme from its name in a key, such as `auto` in `%States-auto`.
impl FromStr for NamingScheme {
    type Err = ParseError;

    fn from_str(scheme: &str) -> Result<NamingScheme, ParseError> {
        match scheme {
            "auto" => Ok(NamingScheme::Auto),
            "enum" => Ok(NamingScheme::Enumerated),
            "marked" => Ok(NamingScheme::Marked),
            "chars" => Ok(NamingScheme::Chars),
            "utf" => Ok(NamingScheme::Utf8),
            suffix => Err(ParseError::UnknownNaming {
                suffix: suffix.to_owned(),
            }),
        }
    }
}

/// Writes the name of the scheme in a key, such as `auto` in `%States-auto`.
impl fmt::Display for NamingScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NamingScheme::Auto => "auto",
            NamingScheme::Enumerated => "enum",
            NamingScheme::Marked => "marked",
            NamingScheme::Chars => "chars",
            NamingScheme::Utf8 => "utf",
        })
    }
}

/// How the names of the states, the symbols or the nodes of an automaton are recognized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Naming<'a> {
    /// The scheme.
    pub scheme: NamingScheme,
    /// The names listed for the scheme [`Enumerated`](NamingScheme::Enumerated).
    pub names: FxHashSet<Cow<'a, str>>,
}

impl Naming<'_> {
    fn into_owned(self) -> Naming<'static> {
        let names = self.names.into_iter().map(|name| name.into_owned().into());

        Naming {
            scheme: self.scheme,
            names: names.collect(),
        }
    }
}

/// A key of a section that is an automaton.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKey {
    Initial,
    Final,
    Levels,
    LevelsNum,
    /// How the names of a kind are recognized.
    Naming(OperandKind, NamingScheme),
}

impl SectionKey {
    /// Reads the key `key` of an automaton of kind `kind`. `None` if it is unknown, and thus ignored.
    ///
    /// A known key with a wrong ending is an error, as ignoring a misspelled key would change the automaton. The
    /// schemes of the format that no reader supports are ignored in a transducer, whose symbols are told by position.
    ///
    /// # Errors
    ///
    /// [`MisspelledKey`](ParseError::MisspelledKey), or [`UnknownNaming`](ParseError::UnknownNaming) for the ending of
    /// a key such as `%States-auto`.
    pub fn parse(key: &str, kind: AutomatonKind) -> Result<Option<SectionKey>, ParseError> {
        let is_known = |known: SectionKey| {
            kind == AutomatonKind::Nft
                || !matches!(known, SectionKey::Levels | SectionKey::LevelsNum)
        };
        let known = KNOWN_KEYS
            .into_iter()
            .find(|&(name, known)| key.starts_with(name) && is_known(known));

        let Some((name, known)) = known else {
            return Ok(None);
        };

        let ending = &key[name.len()..];
        if ending.is_empty() {
            return Ok(Some(known));
        }

        if let SectionKey::Naming(named, _) = known
            && let Some(scheme) = ending.strip_prefix('-')
        {
            if kind == AutomatonKind::Nft
                && named == OperandKind::Symbol
                && UNSUPPORTED_SCHEMES.contains(&scheme)
            {
                return Ok(None);
            }

            return Ok(Some(SectionKey::Naming(named, scheme.parse()?)));
        }

        Err(ParseError::MisspelledKey {
            key: key.to_owned(),
            known: name,
        })
    }
}

/// The known keys by their names. A name comes before those that it starts with.
const KNOWN_KEYS: [(&str, SectionKey); 7] = [
    ("Initial", SectionKey::Initial),
    ("Final", SectionKey::Final),
    ("LevelsNum", SectionKey::LevelsNum),
    ("Levels", SectionKey::Levels),
    (
        "States",
        SectionKey::Naming(OperandKind::State, NamingScheme::Auto),
    ),
    (
        "Alphabet",
        SectionKey::Naming(OperandKind::Symbol, NamingScheme::Auto),
    ),
    (
        "Nodes",
        SectionKey::Naming(OperandKind::Node, NamingScheme::Auto),
    ),
];

/// The values of the keys of a section. The values of a key on several lines follow each other.
pub type Keys<'a> = BTreeMap<&'a str, Vec<Cow<'a, str>>>;

/// A section of a `.mata` text, split into tokens.
///
/// Sections whose type is `Regex` are read without their keys and body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section<'a> {
    /// The type, without the character `@`.
    pub kind: &'a str,
    /// The keys, without the character `%`.
    pub keys: Keys<'a>,
    /// The tokens of all body lines in one vector, which is faster to fill than a vector for each line.
    tokens: Vec<Token<'a>>,
    /// For each body line, the index after its last token.
    line_ends: Vec<usize>,
}

impl<'a> Section<'a> {
    /// Reads the section that starts at the next line of `lines`, if there is one.
    fn read(lines: &mut Lines<'a>) -> Result<Option<Section<'a>>, ParseError> {
        let Some(kind) = lines.next_kind()? else {
            return Ok(None);
        };

        let mut section = Section {
            kind,
            ..Section::default()
        };

        while let Some(line) = lines.next_line()? {
            match line {
                Line::Key { key, values } => add_values(&mut section.keys, key, values),
                Line::Body(tokens) => {
                    section.tokens.extend_from_slice(tokens);
                    section.line_ends.push(section.tokens.len());
                }
            }
        }

        Ok(Some(section))
    }

    /// The only section of `text`.
    #[doc(hidden)]
    pub fn single(text: &'a str) -> Result<Section<'a>, ParseError> {
        let sections = Sections::new(text).collect::<Result<Vec<_>, _>>()?;
        let [section] =
            <[_; 1]>::try_from(sections).map_err(|sections| ParseError::SectionCount {
                num_sections: sections.len(),
            })?;

        Ok(section)
    }

    /// The only section of `text`, which has to be an automaton of kind `kind`.
    #[doc(hidden)]
    pub fn only(text: &'a str, kind: AutomatonKind) -> Result<Section<'a>, ParseError> {
        let section = Section::single(text)?;

        if section.kind.starts_with(kind.name()) {
            Ok(section)
        } else {
            Err(ParseError::WrongKind {
                kind: section.kind.to_owned(),
                required: kind.name(),
            })
        }
    }

    /// Fails if a known key of an automaton of kind `kind` has a wrong ending.
    #[doc(hidden)]
    pub fn check_keys(&self, kind: AutomatonKind) -> Result<(), ParseError> {
        self.keys
            .keys()
            .try_for_each(|key| SectionKey::parse(key, kind).map(|_| ()))
    }

    /// The tokens of each body line. No line is empty.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = &[Token<'a>]> {
        let mut start = 0;

        self.line_ends.iter().map(move |&end| {
            let line = &self.tokens[start..end];
            start = end;

            line
        })
    }
}

/// Prints the type, the keys in alphabetical order and the body. Names are printed without quotes.
impl fmt::Display for Section<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "@{}", self.kind)?;

        for (key, values) in &self.keys {
            write!(f, "%{key}")?;
            for value in values {
                write!(f, " {value}")?;
            }

            writeln!(f)?;
        }

        writeln!(f, "# Body:")?;

        for line in self.lines() {
            for (index, token) in line.iter().enumerate() {
                let separator = if index == 0 { "" } else { " " };
                write!(f, "{separator}{token}")?;
            }

            writeln!(f)?;
        }

        Ok(())
    }
}

/// The sections of a `.mata` text in their order. The iterator ends after the first error.
///
/// ```
/// use mata_syntax::parser::{ParseError, Sections};
///
/// let text = "@NFA-explicit\n%Initial q0\nq0 a q1\n@Regex\na*\n";
/// let sections = Sections::new(text).collect::<Result<Vec<_>, _>>()?;
///
/// assert_eq!(sections.len(), 2);
/// assert_eq!(sections[0].kind, "NFA-explicit");
/// assert_eq!(sections[0].keys["Initial"], ["q0"]);
///
/// let line = sections[0].lines().next().unwrap();
/// assert_eq!(line[1].source(), "a");
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct Sections<'a> {
    /// `None` after an error.
    lines: Option<Lines<'a>>,
}

impl<'a> Sections<'a> {
    /// The sections of `text`.
    #[must_use]
    pub fn new(text: &'a str) -> Sections<'a> {
        Sections {
            lines: Some(Lines::new(text)),
        }
    }
}

impl<'a> Iterator for Sections<'a> {
    type Item = Result<Section<'a>, ParseError>;

    fn next(&mut self) -> Option<Self::Item> {
        let section = Section::read(self.lines.as_mut()?).transpose();
        if matches!(section, Some(Err(_))) {
            self.lines = None;
        }

        section
    }
}

impl FusedIterator for Sections<'_> {}

/// Appends the names `values` to the values of `key`.
pub(super) fn add_values<'a>(keys: &mut Keys<'a>, key: &'a str, values: &[Token<'a>]) {
    keys.entry(key)
        .or_default()
        .extend(values.iter().map(|value| value.name(Quotes::Drop)));
}

/// Reads the text of the next section, up to the type line of the section after it.
///
/// `None` if only blank lines and comments are left. Otherwise [`Sections`] of the text gives one section or an error.
///
/// ```
/// use mata_syntax::parser::{Sections, read_section};
///
/// let mut input = "@NFA\nq0 a q1\n@NFA\nq1 b q0\n".as_bytes();
/// let mut num_sections = 0;
/// while let Some(text) = read_section(&mut input)? {
///     let section = Sections::new(&text).next().unwrap()?;
///     assert_eq!(section.lines().len(), 1);
///     num_sections += 1;
/// }
///
/// assert_eq!(num_sections, 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// Any error of `input`, and [`InvalidData`](io::ErrorKind::InvalidData) if the text is not valid UTF-8.
pub fn read_section(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut text = String::new();
    let mut has_kind = false;

    while let Some(first) = skip_space(input)? {
        if has_kind && first == b'@' {
            break;
        }

        has_kind |= first != b'#';
        input.read_line(&mut text)?;
    }

    Ok(has_kind.then_some(text))
}

/// Skips white space. Returns the first byte after it, which is not skipped, or `None` at the end of `input`.
fn skip_space(input: &mut impl BufRead) -> io::Result<Option<u8>> {
    loop {
        let buffer = match input.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            buffer => buffer?,
        };

        if buffer.is_empty() {
            return Ok(None);
        }

        let num_spaces = buffer.iter().take_while(|&&byte| is_space(byte)).count();
        let first = buffer.get(num_spaces).copied();
        input.consume(num_spaces);
        if first.is_some() {
            return Ok(first);
        }
    }
}

/// Where a token stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Position {
    /// Only a state can be there, and the namings tell whether it is one.
    State,
    /// Only a state can be there, whatever the namings say.
    AnyState,
    Formula,
}

/// How the names of an automaton are recognized.
///
/// A key without an ending, such as `%States`, says the same as `%States-auto`. If a section has several keys for one
/// kind of names, the last of them in alphabetical order gives the scheme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Namings<'a> {
    /// The states, from the keys `%States-...`.
    pub states: Naming<'a>,
    /// The symbols, from the keys `%Alphabet-...`.
    pub symbols: Naming<'a>,
    /// The nodes, from the keys `%Nodes-...`.
    pub nodes: Naming<'a>,
}

impl<'a> Namings<'a> {
    /// Reads the namings from the keys of a section of kind `kind`.
    pub(super) fn from_keys(
        keys: &Keys<'a>,
        kind: AutomatonKind,
    ) -> Result<Namings<'a>, ParseError> {
        let mut namings = Namings::default();

        for (key, names) in keys {
            let Some(SectionKey::Naming(named, scheme)) = SectionKey::parse(key, kind)? else {
                continue;
            };

            let naming = match named {
                OperandKind::State => &mut namings.states,
                OperandKind::Node => &mut namings.nodes,
                _ => &mut namings.symbols,
            };

            naming.scheme = scheme;
            if scheme == NamingScheme::Enumerated {
                naming.names.extend(names.iter().cloned());
            }
        }

        Ok(namings)
    }

    /// Reads the namings from the keys of an NFA if they are [`Auto`](NamingScheme::Auto) or
    /// [`Marked`](NamingScheme::Marked), with one key at most for the names of each kind, and right.
    pub(super) fn from_plain_keys(keys: &Keys<'a>) -> Option<Namings<'a>> {
        let namings = Namings::from_keys(keys, AutomatonKind::Nfa).ok()?;
        namings.check().ok()?;

        let given = keys
            .keys()
            .filter_map(|key| match SectionKey::parse(key, AutomatonKind::Nfa) {
                Ok(Some(SectionKey::Naming(named, scheme))) => Some((named, scheme)),
                _ => None,
            })
            .collect::<Vec<_>>();

        let is_plain = given.iter().enumerate().all(|(index, (named, scheme))| {
            matches!(scheme, NamingScheme::Auto | NamingScheme::Marked)
                && given[..index].iter().all(|(other, _)| other != named)
        });

        is_plain.then_some(namings)
    }

    /// Fails if names of states and other names are both [`Auto`](NamingScheme::Auto).
    pub(super) fn check(&self) -> Result<(), ParseError> {
        let is_auto = |naming: &Naming<'_>| naming.scheme == NamingScheme::Auto;

        if is_auto(&self.states) && !(is_auto(&self.nodes) && is_auto(&self.symbols)) {
            Err(ParseError::AmbiguousNaming)
        } else {
            Ok(())
        }
    }

    /// What `token` is. `None` if its name is unknown.
    pub(super) fn item(&self, token: &NamedToken<'_>, position: Position) -> Option<Item> {
        // A quoted token is a name even if it is the name of an operator.
        if let NamedToken::Plain(token) = token {
            match token.as_bytes() {
                [b'!', ..] => return Some(Item::Operator(Operator::Not)),
                [b'&', ..] => return Some(Item::Operator(Operator::And)),
                [b'|', ..] => return Some(Item::Operator(Operator::Or)),
                b"(" => return Some(Item::Opening),
                b")" => return Some(Item::Closing),
                _ => {}
            }
        }

        self.recognize(token.name(), position).map(Item::Operand)
    }

    /// What `token` is recognized as if it stands for a state.
    #[inline]
    pub(super) fn state(&self, token: &NamedToken<'_>) -> Option<Recognized> {
        // By far the most common case.
        if self.states.scheme == NamingScheme::Marked && token.name().starts_with('q') {
            return Some(Recognized {
                kind: OperandKind::State,
                is_marked: true,
            });
        }

        match self.item(token, Position::State)? {
            Item::Operand(recognized) if recognized.kind == OperandKind::State => Some(recognized),
            _ => None,
        }
    }

    pub(super) fn into_owned(self) -> Namings<'static> {
        Namings {
            states: self.states.into_owned(),
            symbols: self.symbols.into_owned(),
            nodes: self.nodes.into_owned(),
        }
    }

    /// The name of the state that the token `token` without quotes stands for. `None` if it is something else.
    #[doc(hidden)]
    #[must_use]
    #[inline]
    pub fn state_name<'t>(&self, token: &'t str) -> Option<&'t str> {
        self.state(&NamedToken::Plain(token))
            .map(|recognized| recognized.name(token))
    }

    /// The value `value` of the key `%Levels`, a state and its level such as `q1:0`, without the marker of the state.
    ///
    /// # Errors
    ///
    /// [`UnknownToken`](ParseError::UnknownToken) if the state is of no kind of names.
    #[doc(hidden)]
    pub fn unmarked_level<'t>(&self, value: &'t str) -> Result<&'t str, ParseError> {
        let (state, _) = value.split_once(':').unwrap_or((value, ""));

        match self.item(&NamedToken::Plain(state), Position::State) {
            Some(Item::Operand(recognized)) => {
                Ok(&value[state.len() - recognized.name(state).len()..])
            }
            Some(_) => Ok(value),
            None => Err(ParseError::UnknownToken {
                token: state.to_owned(),
            }),
        }
    }

    /// What the token with name `name`, which is not an operator, stands for.
    fn recognize(&self, name: &str, position: Position) -> Option<Recognized> {
        let unmarked = |kind| Recognized {
            kind,
            is_marked: false,
        };
        let marked = |kind| Recognized {
            kind,
            is_marked: true,
        };

        match name {
            "\\true" => return Some(unmarked(OperandKind::True)),
            "\\false" => return Some(unmarked(OperandKind::False)),
            _ => {}
        }

        match (position, self.states.scheme) {
            (Position::Formula, _) => {}
            (_, NamingScheme::Marked) if name.starts_with('q') => {
                return Some(marked(OperandKind::State));
            }
            (Position::AnyState, _) | (_, NamingScheme::Marked | NamingScheme::Auto) => {
                return Some(unmarked(OperandKind::State));
            }
            _ => {}
        }

        // A listed name comes before a marked one, and any other name is of the first kind with the scheme `Auto`.
        let mut by_marker = None;
        let mut by_default = None;

        for (kind, marker, naming) in [
            (OperandKind::State, b'q', &self.states),
            (OperandKind::Node, b'n', &self.nodes),
            (OperandKind::Symbol, b'a', &self.symbols),
        ] {
            match naming.scheme {
                NamingScheme::Enumerated if naming.names.contains(name) => {
                    return Some(unmarked(kind));
                }
                NamingScheme::Marked if name.as_bytes().first() == Some(&marker) => {
                    by_marker = Some(marked(kind));
                }
                NamingScheme::Auto => {
                    by_default.get_or_insert_with(|| unmarked(kind));
                }
                _ => {}
            }
        }

        by_marker.or(by_default)
    }
}

/// The levels of a transducer as the keys of its section give them, by the names of the states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedLevels<'a> {
    /// The number of levels.
    pub num_levels: usize,
    /// The states with their levels in the order of the text. A state can be listed more than once, but only with the
    /// same level, and one that is not listed has level 0.
    pub levels: Vec<(&'a str, Level)>,
}

impl<'a> NamedLevels<'a> {
    /// Reads the values of the key `%Levels`, such as `q0:1`, and those of the key `%LevelsNum`, if there is this key.
    /// Without it, there are two levels.
    ///
    /// ```
    /// use mata_types::Level;
    /// use mata_syntax::parser::{NamedLevels, ParseError};
    ///
    /// let levels = NamedLevels::from_values(&["q0:0", "q1:2"], Some(&["3"]))?;
    /// assert_eq!(levels.num_levels, 3);
    /// assert_eq!(levels.levels, [("q0", Level::new(0)), ("q1", Level::new(2))]);
    ///
    /// let error = NamedLevels::from_values(&["q0:x"], None).unwrap_err();
    /// assert_eq!(error.to_string(), "Bad format of levels: unsupported level x");
    /// # Ok::<(), ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if a value of `%Levels` is not a name, a colon and a number that fits a [`Level`], or if
    /// `%LevelsNum` does not have one such number.
    pub fn from_values<V: AsRef<str>>(
        levels: &'a [V],
        num_levels: Option<&[V]>,
    ) -> Result<NamedLevels<'a>, ParseError> {
        // Collecting results would not make room for all of them at once.
        let mut named_levels = Vec::with_capacity(levels.len());

        for value in levels {
            named_levels.push(read_level(value.as_ref())?);
        }

        let num_levels = match num_levels {
            None => DEFAULT_NUM_LEVELS,
            Some([]) => return Err(ParseError::MissingLevelsNum),
            Some([value]) => {
                let value = value.as_ref();
                let num_levels = value
                    .parse::<u32>()
                    .map_err(|_| ParseError::WrongLevelsNum {
                        value: value.to_owned(),
                    })?;

                num_levels as usize
            }
            Some(_) => return Err(ParseError::SeveralLevelsNum),
        };

        Ok(NamedLevels {
            num_levels,
            levels: named_levels,
        })
    }
}

/// The name of a state and its level.
fn read_level(value: &str) -> Result<(&str, Level), ParseError> {
    let (name, level) = value.split_once(':').unwrap_or((value, ""));

    if level.contains(':') {
        return Err(ParseError::LevelColons {
            value: value.to_owned(),
        });
    }

    Ok((name, Level::new(read_number(level)?)))
}

fn read_number(text: &str) -> Result<u32, ParseError> {
    let out_of_range = || ParseError::LevelOutOfRange {
        level: text.to_owned(),
    };

    match text.parse::<i64>() {
        Ok(number) => number.try_into().map_err(|_| out_of_range()),
        Err(error) => match error.kind() {
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => Err(out_of_range()),
            _ => Err(ParseError::NotALevel {
                level: text.to_owned(),
            }),
        },
    }
}
