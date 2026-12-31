//! The labels of transitions over intervals in the `.mata` format.
//!
//! A label is `<eps>`, a single letter, or a class of letters in brackets.
//!
//! - `[a-z0]` has the letters from `a` to `z` and `0`, and `[^a-z0]` has all symbols but these.
//! - A character stands for its code point, `\u{61}` for the symbol with this hexadecimal number, `\min` for the first
//!   symbol and `\max` for the last one before `EPSILON`.
//! - A backslash before another character takes away its meaning, as in `[\-\]]`.
//! - A quote is written `\u{22}`.

use std::fmt;

use mata_types::alphabet::{DONT_CARE_NAME, EPSILON_NAME};
use mata_types::{Interval, IntervalSet, Symbol};
use thiserror::Error;

/// What is wrong with a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum LabelProblem {
    /// There is no text.
    #[error("an empty label")]
    Empty,
    /// There are several letters without brackets around them.
    #[error("a label outside a class is a single letter")]
    SeveralLetters,
    /// A class goes on to the end of the label.
    #[error("missing ']'")]
    UnclosedClass,
    /// There is text after a class.
    #[error("characters after ']'")]
    AfterClass,
    /// A range such as `a-` in a class.
    #[error("a range without its end")]
    OpenRange,
    /// A range such as `z-a` in a class.
    #[error("a range whose end is below its start")]
    ReversedRange,
    /// The character `-` in a class where no range can be.
    #[error("an unescaped '-' outside a range")]
    Dash,
    /// The character `"`.
    #[error("'\"' is written as \\u{{22}}")]
    Quote,
    /// A backslash at the end of the label.
    #[error("a '\\' escaping nothing")]
    Backslash,
    /// The text `\u{` without a closing brace after it.
    #[error("missing '}}' of '\\u{{'")]
    UnclosedNumber,
    /// Something else than the hexadecimal number of a symbol in `\u{}`.
    #[error("no hexadecimal symbol in '\\u{{...}}'")]
    NotANumber,
    /// The number of `EPSILON`.
    #[error("\\u{{ffffffff}} is EPSILON, written <eps>")]
    Epsilon,
}

/// Error of reading the label of a transition over intervals.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("Invalid interval label '{label}': {problem}")]
pub struct LabelError {
    /// The label.
    pub label: String,
    /// What is wrong with it.
    pub problem: LabelProblem,
}

/// Reads the intervals that a label stands for, which can overlap.
///
/// ```
/// use mata_syntax::parser::{LabelProblem, read_label};
/// use mata_types::Interval;
///
/// assert_eq!(read_label("[a-z0]")?, [Interval::new('a', 'z')?, Interval::from('0')]);
/// assert_eq!(read_label("<eps>")?, [Interval::EPSILON]);
/// assert_eq!(read_label("ab").unwrap_err().problem, LabelProblem::SeveralLetters);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`LabelError`] if the label is malformed.
pub fn read_label(label: impl AsRef<str>) -> Result<Vec<Interval>, LabelError> {
    let label = unquoted(label.as_ref());

    intervals(label).map_err(|problem| LabelError {
        label: label.to_owned(),
        problem,
    })
}

/// Reads the intervals that a label of a transducer stands for, which can also be `<dntcr>`.
#[doc(hidden)]
pub fn read_tape_label(label: &str) -> Result<Vec<Interval>, LabelError> {
    if unquoted(label) == DONT_CARE_NAME {
        Ok(vec![Symbol::DONT_CARE.into()])
    } else {
        read_label(label)
    }
}

/// Writes the label for all symbols of `interval`, which [`read_label`] reads back.
///
/// Digits and letters of ASCII stand for themselves, and other symbols are written by their numbers.
///
/// # Errors
///
/// If `output` fails.
pub fn write_label(interval: impl Into<Interval>, output: &mut impl fmt::Write) -> fmt::Result {
    let interval = interval.into();

    if interval.is_epsilon() {
        return output.write_str(EPSILON_NAME);
    }

    output.write_char('[')?;
    write_letter(interval.start(), output)?;

    if interval.start() != interval.end() {
        output.write_char('-')?;
        write_letter(interval.end(), output)?;
    }

    output.write_char(']')
}

/// Writes the label for all symbols of `interval` in a transducer, where [`DONT_CARE`](Symbol::DONT_CARE) has a name.
#[doc(hidden)]
pub fn write_tape_label(interval: Interval, output: &mut impl fmt::Write) -> fmt::Result {
    if interval == Symbol::DONT_CARE.into() {
        output.write_str(DONT_CARE_NAME)
    } else {
        write_label(interval, output)
    }
}

/// A name can keep its quotes. No letter is a quote, so they are not a part of the label.
fn unquoted(label: &str) -> &str {
    label.strip_circumfix('"', '"').unwrap_or(label)
}

/// Reads the letters at the start of a text that is not empty.
#[derive(Clone, Copy, Debug)]
struct Letters<'a> {
    rest: &'a str,
}

impl Letters<'_> {
    fn next_in_class(&mut self) -> Result<Symbol, LabelProblem> {
        if self.rest.starts_with('-') {
            Err(LabelProblem::Dash)
        } else {
            self.next_outside()
        }
    }

    fn next_outside(&mut self) -> Result<Symbol, LabelProblem> {
        if let Some(rest) = self.rest.strip_prefix(r"\u{") {
            let (digits, rest) = rest.split_once('}').ok_or(LabelProblem::UnclosedNumber)?;
            self.rest = rest;

            return symbol_of_digits(digits);
        }

        for (name, symbol) in [(r"\min", Symbol::new(0)), (r"\max", Symbol::DONT_CARE)] {
            if let Some(rest) = self.rest.strip_prefix(name) {
                self.rest = rest;
                return Ok(symbol);
            }
        }

        let escaped = self.rest.strip_prefix('\\');
        let mut chars = escaped.unwrap_or(self.rest).chars();

        match chars.next() {
            None => Err(LabelProblem::Backslash),
            Some('"') if escaped.is_none() => Err(LabelProblem::Quote),
            Some(char) => {
                self.rest = chars.as_str();
                Ok(Symbol::new(char.into()))
            }
        }
    }
}

fn intervals(label: &str) -> Result<Vec<Interval>, LabelProblem> {
    if label == EPSILON_NAME {
        return Ok(vec![Interval::EPSILON]);
    }

    if label.is_empty() {
        return Err(LabelProblem::Empty);
    }

    let Some(class) = label.strip_prefix('[') else {
        let mut letters = Letters { rest: label };
        let letter = letters.next_outside()?;

        return if letters.rest.is_empty() {
            Ok(vec![letter.into()])
        } else {
            Err(LabelProblem::SeveralLetters)
        };
    };

    match class.strip_prefix('^') {
        Some(class) => {
            let excluded = IntervalSet::from_iter(class_items(class)?);
            Ok(excluded.complement().to_vec())
        }
        None => class_items(class),
    }
}

/// The letters and ranges of a class, from its opening bracket on.
fn class_items(class: &str) -> Result<Vec<Interval>, LabelProblem> {
    let mut letters = Letters { rest: class };
    let mut items = Vec::new();

    while !letters.rest.is_empty() {
        if let Some(rest) = letters.rest.strip_prefix(']') {
            return if rest.is_empty() {
                Ok(items)
            } else {
                Err(LabelProblem::AfterClass)
            };
        }

        let start = letters.next_in_class()?;

        let end = match letters.rest.strip_prefix('-') {
            None => start,
            Some(rest) if rest.is_empty() || rest.starts_with(']') => {
                return Err(LabelProblem::OpenRange);
            }
            Some(rest) => {
                letters.rest = rest;
                letters.next_in_class()?
            }
        };

        items.push(Interval::new(start, end).map_err(|_| LabelProblem::ReversedRange)?);
    }

    Err(LabelProblem::UnclosedClass)
}

fn symbol_of_digits(digits: &str) -> Result<Symbol, LabelProblem> {
    // The parser of the standard library would also take a leading `+`.
    let is_number = digits.bytes().all(|byte| byte.is_ascii_hexdigit());

    let symbol = u32::from_str_radix(digits, 16)
        .ok()
        .filter(|_| is_number)
        .map(Symbol::new)
        .ok_or(LabelProblem::NotANumber)?;

    if symbol.is_epsilon() {
        Err(LabelProblem::Epsilon)
    } else {
        Ok(symbol)
    }
}

fn write_letter(symbol: Symbol, output: &mut impl fmt::Write) -> fmt::Result {
    match u8::try_from(symbol) {
        Ok(byte) if byte.is_ascii_alphanumeric() => output.write_char(byte.into()),
        _ => {
            output.write_str(r"\u{")?;
            write_hexadecimal(symbol.value(), output)?;

            output.write_char('}')
        }
    }
}

/// Writes `number`, much faster than the formatting of the standard library.
fn write_hexadecimal(number: u32, output: &mut impl fmt::Write) -> fmt::Result {
    let num_digits = number.bit_width().div_ceil(4).max(1);

    (0..num_digits)
        .rev()
        .filter_map(|place| char::from_digit(number >> (4 * place) & 0xF, 16))
        .try_for_each(|digit| output.write_char(digit))
}
