//! The lines of a `.mata` text and the tokens on them, which all the readers share, and how names are quoted.

use std::borrow::Cow;
use std::fmt;

use mata_types::alphabet::{
    DONT_CARE_NAME, EPSILON_NAME, LevelNameToSymbol, LevelSymbolToName, NameToSymbol, SymbolToName,
};
use mata_types::{AlphabetError, Level, Symbol};
use memchr::memchr;

use super::ParseError;

/// The type of the sections whose bodies are not read.
const REGEX_KIND: &str = "Regex";

/// What a byte is outside of quotes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ByteKind {
    Name,
    Space,
    /// The start of a comment.
    Comment,
    Parenthesis,
    Operator,
    Quote,
    /// The start of a type or a key.
    Marker,
}

impl ByteKind {
    const fn is_separator(self) -> bool {
        matches!(
            self,
            ByteKind::Space | ByteKind::Comment | ByteKind::Parenthesis
        )
    }
}

/// The kinds of all bytes. A table is faster than comparisons on the names, which are most of a text.
const BYTE_KINDS: [ByteKind; 256] = {
    let mut kinds = [ByteKind::Name; 256];
    let mut byte = 0;

    while byte < 128 {
        kinds[byte as usize] = match byte {
            b'#' => ByteKind::Comment,
            b'(' | b')' => ByteKind::Parenthesis,
            b'&' | b'|' | b'!' => ByteKind::Operator,
            b'"' => ByteKind::Quote,
            b'@' | b'%' => ByteKind::Marker,
            _ if is_space(byte) => ByteKind::Space,
            _ => ByteKind::Name,
        };
        byte += 1;
    }

    kinds
};

/// The symbols that have the same name in every alphabet.
const RESERVED_NAMES: [(Symbol, &str); 2] = [
    (Symbol::EPSILON, EPSILON_NAME),
    (Symbol::DONT_CARE, DONT_CARE_NAME),
];

/// What becomes of the quotes around a quoted token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Quotes {
    /// The quotes are not a part of the name. This is the default.
    #[default]
    Drop,
    /// The quotes are a part of the name, which tells the name `"a"` from `a`.
    Keep,
}

/// A token of a body line, a slice of the text with its quotes and escapes.
///
/// A quoted token stands for a name even when the name is that of an operator, such as `&`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Token<'a>(&'a str);

impl<'a> Token<'a> {
    /// The token that `source`, with its quotes if it has them, is read as.
    const fn new(source: &'a str) -> Token<'a> {
        Token(source)
    }

    /// The token as it stands in the text.
    #[must_use]
    pub const fn source(self) -> &'a str {
        self.0
    }

    /// Whether the token is in quotes.
    #[must_use]
    #[inline]
    pub fn is_quoted(self) -> bool {
        self.0.starts_with('"')
    }

    /// Whether the token is an operator or a parenthesis of a formula.
    #[doc(hidden)]
    #[must_use]
    pub fn is_syntax(self) -> bool {
        matches!(self.0, "&" | "|" | "!" | "(" | ")")
    }

    /// The name that the token stands for.
    ///
    /// In quotes, `\"` stands for a quote, `\\` for a backslash and `\n` for a line break. A backslash before another
    /// character is a part of the name.
    #[must_use]
    #[inline]
    pub fn name(self, quotes: Quotes) -> Cow<'a, str> {
        let Some(rest) = self.0.strip_prefix('"') else {
            return self.0.into();
        };

        let inner = rest.strip_suffix('"').unwrap_or(rest);

        match (quotes, unescape(inner)) {
            (Quotes::Drop, name) => name,
            (Quotes::Keep, Cow::Borrowed(_)) => self.0.into(),
            (Quotes::Keep, Cow::Owned(name)) => format!("\"{name}\"").into(),
        }
    }
}

/// Prints the name without quotes.
impl fmt::Display for Token<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name(Quotes::Drop))
    }
}

/// A token by the name that it stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NamedToken<'a> {
    /// A token without quotes.
    Plain(&'a str),
    /// The name of a token in quotes.
    Quoted(Cow<'a, str>),
}

impl<'a> NamedToken<'a> {
    /// The token `token`, whose name keeps its quotes if `quotes` says so.
    pub(super) fn new(token: Token<'a>, quotes: Quotes) -> NamedToken<'a> {
        if token.is_quoted() {
            NamedToken::Quoted(token.name(quotes))
        } else {
            NamedToken::Plain(token.source())
        }
    }

    /// The name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            NamedToken::Plain(name) => name,
            NamedToken::Quoted(name) => name,
        }
    }

    /// The name, borrowed from where the token borrows it.
    pub(super) fn to_name(&self) -> Cow<'a, str> {
        match self {
            NamedToken::Plain(name) => (*name).into(),
            NamedToken::Quoted(name) => name.clone(),
        }
    }

    /// Whether the token was in quotes.
    #[must_use]
    pub const fn is_quoted(&self) -> bool {
        matches!(self, NamedToken::Quoted(_))
    }

    /// Whether the token is an operator or a parenthesis of a formula.
    pub(super) fn is_syntax(&self) -> bool {
        matches!(self, NamedToken::Plain("&" | "|" | "!" | "(" | ")"))
    }
}

/// Reads the name without its quotes.
impl<'a> From<Token<'a>> for NamedToken<'a> {
    fn from(token: Token<'a>) -> NamedToken<'a> {
        NamedToken::new(token, Quotes::Drop)
    }
}

/// A line of a section, together with the lines that a trailing backslash joins to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line<'a, 'l> {
    /// `%KEY value value ...`
    Key {
        /// The key, without the character `%`.
        key: &'a str,
        /// The tokens after the key.
        values: &'l [Token<'a>],
    },
    /// A line of the body, which is not empty.
    Body(&'l [Token<'a>]),
}

/// Reads a text line by line. The tokens of a line live only until the next one, so that a long text takes no memory.
///
/// ```
/// use mata_syntax::parser::{Line, Lines, ParseError};
///
/// let mut lines = Lines::new("@NFA # comment\n%Initial q0\nq0 a \\\n q1\n");
/// assert_eq!(lines.next_kind()?, Some("NFA"));
/// assert!(matches!(lines.next_line()?, Some(Line::Key { key: "Initial", .. })));
/// assert!(matches!(lines.next_line()?, Some(Line::Body([_, _, _]))));
/// assert_eq!(lines.next_line()?, None);
/// assert_eq!(lines.next_kind()?, None);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct Lines<'a> {
    /// The text from the next line on, without white space at its start.
    rest: &'a str,
    tokens: Vec<Token<'a>>,
}

impl<'a> Lines<'a> {
    /// The lines of `text`.
    #[must_use]
    pub fn new(text: &'a str) -> Lines<'a> {
        Lines {
            rest: trim_start(text),
            tokens: Vec::new(),
        }
    }

    /// The text that is not read yet, from the next line on.
    #[must_use]
    pub const fn rest(&self) -> &'a str {
        self.rest
    }

    /// Skips the next section and returns its text, which is not checked. `None` if only blank lines and comments are
    /// left.
    ///
    /// ```
    /// use mata_syntax::parser::Lines;
    ///
    /// let mut lines = Lines::new("# two\n@NFA\nq0 a q1\n@NFA\nq1 b q0\n# end\n");
    /// assert_eq!(lines.next_section(), Some("# two\n@NFA\nq0 a q1\n"));
    /// assert_eq!(lines.next_section(), Some("@NFA\nq1 b q0\n# end\n"));
    /// assert_eq!(lines.next_section(), None);
    /// ```
    pub fn next_section(&mut self) -> Option<&'a str> {
        let text = self.rest;

        while self.next_physical_line()?.starts_with('#') {}
        self.skip_body();

        Some(&text[..text.len() - self.rest.len()])
    }

    /// Reads the type line of the next section and returns the type. `None` if only blank lines and comments are left.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the next line is not a type line.
    pub fn next_kind(&mut self) -> Result<Option<&'a str>, ParseError> {
        while let Some(line) = self.next_physical_line() {
            if line.starts_with('#') {
                continue;
            }

            let missing_type = || ParseError::MissingType {
                line: line.to_owned(),
            };
            let text = line.strip_prefix('@').ok_or_else(missing_type)?;
            let kind_len = text
                .find(['"', '(', ')', '#', '%', '@', '\\', ' ', '\t', '\r'])
                .unwrap_or(text.len());

            let (kind, rest) = text.split_at(kind_len);
            if kind.is_empty() {
                return Err(missing_type());
            }

            let rest = trim_start(rest);

            if !rest.is_empty() && !rest.starts_with('#') {
                return Err(ParseError::AfterType {
                    rest: rest.to_owned(),
                    line: line.to_owned(),
                });
            }

            if kind == REGEX_KIND {
                self.skip_body();
            }

            return Ok(Some(kind));
        }

        Ok(None)
    }

    /// Reads the next line of the section that has a token. `None` at the end of the section.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the line is malformed.
    pub fn next_line(&mut self) -> Result<Option<Line<'a, '_>>, ParseError> {
        self.tokens.clear();
        // The last physical line that has tokens, without the backslash at its end.
        let mut line = "";

        loop {
            let next = if self.rest.starts_with('@') {
                None
            } else {
                self.next_physical_line()
            };

            let Some(next) = next else {
                if self.tokens.is_empty() {
                    return Ok(None);
                }

                return Err(ParseError::MissingContinuation {
                    line: line.to_owned(),
                });
            };

            let continued = next.strip_suffix('\\');
            let next = continued.unwrap_or(next);
            let num_tokens = self.tokens.len();
            tokenize(next, &mut self.tokens)?;

            // A line without tokens neither ends nor starts a continuation.
            if self.tokens.len() > num_tokens {
                line = next;
                if continued.is_none() {
                    break;
                }
            }
        }

        match self.tokens[0].source().strip_prefix('%') {
            None => Ok(Some(Line::Body(&self.tokens))),
            Some("") => Err(ParseError::EmptyKey {
                line: line.to_owned(),
            }),
            Some(key) => Ok(Some(Line::Key {
                key,
                values: &self.tokens[1..],
            })),
        }
    }

    /// The next line that is not blank, from its first character on.
    fn next_physical_line(&mut self) -> Option<&'a str> {
        if self.rest.is_empty() {
            return None;
        }

        let line_len = memchr(b'\n', self.rest.as_bytes()).unwrap_or(self.rest.len());
        let (line, rest) = self.rest.split_at(line_len);
        // The line break is white space too.
        self.rest = trim_start(rest);

        Some(line)
    }

    fn skip_body(&mut self) {
        while !self.rest.starts_with('@') && self.next_physical_line().is_some() {}
    }
}

/// Writes `name` as a token of the `.mata` format, in quotes if it would not be read back as one name without them.
///
/// ```
/// use mata_syntax::parser::quote_name;
///
/// assert_eq!(quote_name("abc"), "abc");
/// assert_eq!(quote_name("a b"), r#""a b""#);
/// assert_eq!(quote_name(r#"say "a\b""#), r#""say \"a\\b\"""#);
/// ```
#[must_use]
pub fn quote_name(name: &str) -> Cow<'_, str> {
    if is_plain(name) {
        name.into()
    } else {
        quote(name).into()
    }
}

/// The token for `symbol` in the `.mata` format, by its name in `names`. [`read_symbol`] reads it back.
///
/// # Errors
///
/// Any error of `names`.
pub fn symbol_text(
    symbol: impl Into<Symbol>,
    names: &(impl SymbolToName + ?Sized),
) -> Result<Cow<'_, str>, AlphabetError> {
    symbol_text_on_level(symbol.into(), Level::ZERO, names)
}

/// The token for `symbol` in the `.mata` format, by its name on `level` in `names`.
#[doc(hidden)]
pub fn symbol_text_on_level(
    symbol: Symbol,
    level: Level,
    names: &(impl LevelSymbolToName + ?Sized),
) -> Result<Cow<'_, str>, AlphabetError> {
    let name = symbol_name(symbol, level, names)?;

    if is_plain(&name) {
        Ok(name)
    } else {
        Ok(quote(&name).into())
    }
}

/// The name of `symbol` on `level` in `names`, unless the format reserves one.
#[doc(hidden)]
pub fn symbol_name(
    symbol: Symbol,
    level: Level,
    names: &(impl LevelSymbolToName + ?Sized),
) -> Result<Cow<'_, str>, AlphabetError> {
    let mut reserved = RESERVED_NAMES.iter();
    match reserved.find(|(reserved, _)| *reserved == symbol) {
        Some(&(_, name)) => Ok(name.into()),
        None => names.name_on_level(symbol, level),
    }
}

/// The symbol that the name `name` of a token stands for, translated by `names` unless the format reserves it.
///
/// ```
/// use mata_types::alphabet::Numbers;
/// use mata_syntax::parser::{read_symbol, symbol_text};
/// use mata_types::{AlphabetError, Symbol};
///
/// assert_eq!(symbol_text(Symbol::DONT_CARE, &Numbers)?, "<dntcr>");
/// assert_eq!(read_symbol("<dntcr>", &mut Numbers)?, Symbol::DONT_CARE);
/// assert_eq!(read_symbol("7", &mut Numbers)?, Symbol::new(7));
/// # Ok::<(), AlphabetError>(())
/// ```
///
/// # Errors
///
/// Any error of `names`.
pub fn read_symbol(
    name: impl AsRef<str>,
    names: &mut (impl NameToSymbol + ?Sized),
) -> Result<Symbol, AlphabetError> {
    read_symbol_on_level(name.as_ref(), Level::ZERO, names)
}

/// The symbol that the name `name` of a token stands for on `level`, translated by `names` unless the format reserves
/// it.
#[doc(hidden)]
#[inline]
pub fn read_symbol_on_level(
    name: &str,
    level: Level,
    names: &mut (impl LevelNameToSymbol + ?Sized),
) -> Result<Symbol, AlphabetError> {
    let mut reserved = RESERVED_NAMES.iter();
    match reserved.find(|(_, reserved)| *reserved == name) {
        Some(&(symbol, _)) => Ok(symbol),
        None => names.symbol_on_level(name, level),
    }
}

/// The `text` without the white space at its start.
fn trim_start(text: &str) -> &str {
    let start = text
        .bytes()
        .position(|byte| !is_space(byte))
        .unwrap_or(text.len());

    &text[start..]
}

/// Appends the tokens of `line` up to a comment.
fn tokenize<'a>(line: &'a str, tokens: &mut Vec<Token<'a>>) -> Result<(), ParseError> {
    let bytes = line.as_bytes();
    let mut end = 0;

    while let Some(&byte) = bytes.get(end) {
        let start = end;

        end += match BYTE_KINDS[byte as usize] {
            ByteKind::Space => {
                end += 1;
                continue;
            }
            ByteKind::Comment => break,
            ByteKind::Operator | ByteKind::Parenthesis => 1,
            ByteKind::Name => name_len(&bytes[start..]),
            ByteKind::Marker if start == 0 => 1 + name_len(&bytes[1..]),
            ByteKind::Quote if start == run_start(bytes, start) => quoted_len(&line[start..])?,
            ByteKind::Marker | ByteKind::Quote => return Err(misplaced(line, start)),
        };

        tokens.push(Token::new(&line[start..end]));
    }

    Ok(())
}

/// The length of the name at the start of `bytes`.
fn name_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&byte| BYTE_KINDS[byte as usize] == ByteKind::Name)
        .count()
}

/// The length of the quoted token at the start of `text`.
fn quoted_len(text: &str) -> Result<usize, ParseError> {
    let bytes = text.as_bytes();
    let mut end = 1;
    while bytes.get(end).is_some_and(|&byte| byte != b'"') {
        // The character after a backslash never ends the token.
        end += if bytes[end] == b'\\' { 2 } else { 1 };
    }

    if end >= bytes.len() {
        return Err(ParseError::UnclosedQuotes {
            token: unescape(&text[1..]).into_owned(),
        });
    }

    if let Some(&next) = bytes.get(end + 1)
        && !is_space(next)
        && next != b'#'
        && next != b')'
    {
        return Err(ParseError::MisplacedQuotes {
            before: format!("\"{}", unescape(&text[1..end])),
            after: text[end + 1..].to_owned(),
        });
    }

    Ok(end + 1)
}

/// The start of the run of characters without white space and parentheses that reaches up to `index`.
fn run_start(bytes: &[u8], index: usize) -> usize {
    bytes[..index]
        .iter()
        .rposition(|&byte| BYTE_KINDS[byte as usize].is_separator())
        .map_or(0, |separator| separator + 1)
}

/// The error for the quote, `@` or `%` at `index` of `line`, which may not be there.
fn misplaced(line: &str, index: usize) -> ParseError {
    let run = &line[run_start(line.as_bytes(), index)..];

    // A character inside the run is reported rather than the first one.
    let inner = run
        .bytes()
        .map(|byte| BYTE_KINDS[byte as usize])
        .enumerate()
        .skip(1)
        .take_while(|(_, kind)| !kind.is_separator())
        .find(|(_, kind)| matches!(kind, ByteKind::Marker | ByteKind::Quote));

    match inner {
        Some((index, ByteKind::Quote)) => ParseError::MisplacedQuotes {
            before: run[..index].to_owned(),
            after: run[index..].to_owned(),
        },
        Some((index, _)) => ParseError::MisplacedCharacter {
            character: run.as_bytes()[index].into(),
            text: run.to_owned(),
        },
        None if run.starts_with('@') => ParseError::MisplacedType {
            line: line.to_owned(),
        },
        None => ParseError::MisplacedKey {
            line: line.to_owned(),
        },
    }
}

/// The text of a quoted token whose source between the quotes is `source`.
fn unescape(source: &str) -> Cow<'_, str> {
    if !source.contains('\\') {
        return source.into();
    }

    let mut text = String::with_capacity(source.len());
    let mut chars = source.chars();

    while let Some(character) = chars.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }

        match chars.next() {
            Some('n') => text.push('\n'),
            Some(escaped @ ('"' | '\\')) => text.push(escaped),
            Some(escaped) => text.extend(['\\', escaped]),
            None => text.push('\\'),
        }
    }

    text.into()
}

/// Whether `byte` separates tokens. Unlike the function of the standard library, it includes the vertical tab.
pub(super) const fn is_space(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'\x0B'
}

/// Whether `name` is read as one name without quotes.
fn is_plain(name: &str) -> bool {
    let is_special = |byte| is_space(byte) || b"\"#()!&|\\@%".contains(&byte);
    !name.is_empty() && !name.bytes().any(is_special)
}

/// The token in quotes with the name `name`.
fn quote(name: &str) -> String {
    let escaped = name
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");

    format!("\"{escaped}\"")
}
