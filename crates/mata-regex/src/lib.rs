//! Regular expressions in the RE2 syntax, turned into automata over bytes and made of automata.
//!
//! [`parse`] reads a pattern, and [`to_string`] writes one for the language of an automaton. A pattern with letters
//! outside of ASCII, or with classes of such letters, needs the option [`Utf8`](Encoding::Utf8). The module [`writer`]
//! finds shorter patterns and writes terms of SMT-LIB.
//!
//! ```
//! let nfa = mata_regex::parse("a(b|bb)*")?;
//! assert_eq!(nfa.num_states(), 3);
//! assert_eq!(mata_regex::to_string(&nfa.minimize())?, "ab*");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`RegexProgram::new`] reads a pattern with options. Its result has the states and the edges of an automaton that
//! accepts exactly the words that the pattern matches as a whole. By [`From`], it becomes an [`Nfa`] or an
//! [`IntervalNfa`](mata_core::IntervalNfa). An automaton of another library can be built from the states and the edges.
//!
//! ```
//! use mata_core::{IntervalNfa, Nfa};
//! use mata_regex::{Encoding, RegexOptions, RegexProgram};
//!
//! // The default options.
//! let program = "a[0-9]*".parse::<RegexProgram>()?;
//! assert_eq!(program.edges().len(), 2);
//!
//! // One transition reads all digits.
//! let nfa = IntervalNfa::from(&program);
//! assert_eq!(nfa.delta.num_transitions(), 2);
//!
//! let options = RegexOptions { encoding: Encoding::Utf8, ..RegexOptions::default() };
//! let nfa = Nfa::from(RegexProgram::new("\u{17E}", options)?);
//! assert_eq!(nfa.num_states(), 3);
//! # Ok::<(), mata_regex::RegexError>(())
//! ```
//!
//! # Syntax
//!
//! The syntax is that of [RE2](https://github.com/google/re2/wiki/Syntax) with the options of its Perl mode.
//!
//! - Anchors and word boundaries (`^`, `$`, `\A`, `\z`, `\b`, `\B`) are accepted and match the empty word everywhere.
//! - Captures and greediness have no effect on the language and are only checked.
//! - `\d`, `\s`, `\w` and the classes such as `[[:alpha:]]` are ASCII only.
//! - `.` does not match `\n` unless the flag `s` is set.
//! - A number of repetitions is at most 1000, also as the product over nested repetitions.
//! - `\p{..}` takes a general category (`L`, `Lu`), a script (`Greek`) or `Any`. Without [`Utf8`](Encoding::Utf8),
//!   there are only the characters up to U+00FF, so `\p{Greek}` matches nothing and `\x{3b1}` is an error.
//! - A `{` that does not start a number of repetitions stands for itself.
//!
//! With [`Utf8`](Encoding::Utf8), a class accepts the UTF-8 encodings of its characters. As in RE2, the complement of a
//! class also accepts the three-byte encodings of the surrogates, and a class with all characters from U+0080 up
//! accepts every lead byte from `C2` to `F4` followed by the right number of continuation bytes.
//!
//! # Limits
//!
//! A short pattern can stand for a very large automaton, so [`RegexOptions`] has limits on the memory and on the
//! transitions.
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

mod parser;
mod program;
mod tree;
pub mod writer;

use mata_core::Nfa;

use writer::{Regex, ToRegexError};

pub use parser::SyntaxError;
pub use program::{ByteEdge, Encoding, EpsilonEdge, RegexError, RegexOptions, RegexProgram};

/// The most bytes that [`to_string`] writes, 64 MiB.
#[doc(hidden)]
pub const MAX_TEXT_LEN: u64 = 64 << 20;

/// The automaton of the words that `pattern` matches as a whole, with the default [`RegexOptions`].
///
/// Every byte of the pattern is one character by default, but a letter outside of ASCII has several bytes. A pattern
/// with such a letter, or with a class of such letters, needs the option [`Utf8`](Encoding::Utf8). The example shows
/// the two steps for it.
///
/// ```
/// use mata_core::Nfa;
/// use mata_regex::{Encoding, RegexError, RegexOptions, RegexProgram};
///
/// let nfa = mata_regex::parse("a+b")?;
/// assert!(nfa.accepts(b"aab"));
///
/// // An optional letter U+00E9, whose bytes are C3 and A9.
/// let options = RegexOptions { encoding: Encoding::Utf8, ..RegexOptions::default() };
/// let nfa = Nfa::from(RegexProgram::new("\u{E9}?", options)?);
/// assert!(nfa.accepts("\u{E9}".bytes()));
/// assert!(nfa.accepts(b""));
///
/// // Without the options, only the second byte is optional.
/// let nfa = mata_regex::parse("\u{E9}?")?;
/// assert!(nfa.accepts(b"\xC3"));
/// assert!(!nfa.accepts(b""));
/// # Ok::<(), RegexError>(())
/// ```
///
/// # Errors
///
/// A [`RegexError`] if `pattern` is not a regular expression in this syntax, or if its automaton gets too large.
pub fn parse(pattern: impl AsRef<str>) -> Result<Nfa, RegexError> {
    pattern.as_ref().parse::<RegexProgram>().map(Nfa::from)
}

/// The text of a regular expression for the language of `automaton`, an [`Nfa`] or an
/// [`IntervalNfa`](mata_core::IntervalNfa) whose symbols are code points.
///
/// The text has only ASCII characters. If the automaton has symbols above 255, [`RegexProgram::new`] reads it back with
/// [`Utf8`](Encoding::Utf8) only. The text can be much longer than the automaton, so there is a limit of 64 MiB. A
/// [`Regex`] has none, and it can be printed into a file.
///
/// ```
/// use mata_core::Nfa;
/// use mata_regex::writer::ToRegexError;
///
/// let nfa = Nfa::from_word(b"a.");
/// assert_eq!(mata_regex::to_string(&nfa)?, r"a\.");
/// # Ok::<(), ToRegexError>(())
/// ```
///
/// # Errors
///
/// The errors of the conversion of `automaton` into a [`Regex`], and [`TooLong`](ToRegexError::TooLong) for a text
/// above the limit.
pub fn to_string<'a, A>(automaton: &'a A) -> Result<String, ToRegexError>
where
    Regex: TryFrom<&'a A, Error = ToRegexError>,
{
    let regex = Regex::try_from(automaton)?;
    let len = regex.text_len();

    if len > MAX_TEXT_LEN {
        return Err(ToRegexError::TooLong {
            len,
            max_len: MAX_TEXT_LEN,
        });
    }

    Ok(regex.to_string())
}
