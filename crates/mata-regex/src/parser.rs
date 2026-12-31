//! The RE2 syntax.
//!
//! The parser reads the pattern once from left to right and keeps the open groups on a stack of its own. The errors
//! come at the same places as in RE2 and quote the same part of the pattern.

use std::mem;

use thiserror::Error;

use crate::tree::{Class, Count, MAX_REPETITIONS, NodeId, Tree};
use crate::{Encoding, RegexError};

/// The flags that change the language. The others only have to be known.
#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    /// The flag `i`.
    fold_case: bool,
    /// The flag `s`.
    dot_newline: bool,
}

/// What is wrong with a pattern. The strings are the part of the pattern that is to blame.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum SyntaxError {
    /// An escape sequence with no meaning, such as a back reference, or a class at the end of a range, as in `[a-\d]`.
    #[error("invalid escape sequence: {0}")]
    Escape(String),
    /// A range from a larger to a smaller character, or a class with an unknown name.
    #[error("invalid character class range: {0}")]
    ClassRange(String),
    /// A class without its closing bracket.
    #[error("missing ]: {0}")]
    MissingBracket(String),
    /// A group without its closing parenthesis.
    #[error("missing ): {0}")]
    MissingParenthesis(String),
    /// A closing parenthesis without its group.
    #[error("unexpected ): {0}")]
    UnexpectedParenthesis(String),
    /// A backslash at the end of the pattern.
    #[error("trailing \\")]
    TrailingBackslash,
    /// A repetition of nothing.
    #[error("no argument for repetition operator: {0}")]
    RepetitionArgument(String),
    /// Too many repetitions, or bounds in the wrong order.
    #[error("invalid repetition size: {0}")]
    RepetitionSize(String),
    /// A repetition right after another one.
    #[error("bad repetition operator: {0}")]
    RepetitionOperator(String),
    /// A group with unknown flags.
    #[error("invalid perl operator: {0}")]
    Flags(String),
    /// A pattern that is not valid UTF-8.
    #[error("invalid UTF-8")]
    Utf8,
    /// A named group whose name is not a word.
    #[error("invalid named capture group: {0}")]
    GroupName(String),
}

#[derive(Clone, Copy, Debug)]
struct Item {
    node: NodeId,
    /// The largest product of the numbers of nested repetitions, at least 1.
    repetitions: u32,
}

#[derive(Debug, Default)]
struct Group {
    /// The flags outside of the group.
    outer_flags: Flags,
    /// The finished branches.
    branches: Vec<NodeId>,
    /// The items of the current branch.
    items: Vec<Item>,
    /// The largest number of repetitions in a finished branch.
    repetitions: u32,
}

#[derive(Debug)]
struct Parser<'p> {
    pattern: &'p str,
    /// The unread end of the pattern.
    rest: &'p str,
    encoding: Encoding,
    flags: Flags,
    tree: Tree,
    /// The innermost open group, at first the whole pattern.
    group: Group,
    /// The groups around it, the innermost last.
    outer: Vec<Group>,
    /// Where the repetition starts that ends right before the unread part.
    repetition: Option<usize>,
}

impl<'p> Parser<'p> {
    fn new(pattern: &'p str, encoding: Encoding) -> Parser<'p> {
        Parser {
            pattern,
            rest: pattern,
            encoding,
            flags: Flags::default(),
            tree: Tree::default(),
            group: Group::default(),
            outer: Vec::new(),
            repetition: None,
        }
    }

    fn parse(mut self) -> Result<(Tree, NodeId), SyntaxError> {
        while !self.rest.is_empty() {
            let start = self.position();

            if let Some(count) = self.count() {
                self.repeat(start, count)?;
                self.repetition = Some(start);
            } else {
                self.parse_item()?;
                self.repetition = None;
            }
        }

        if !self.outer.is_empty() {
            return Err(SyntaxError::MissingParenthesis(self.pattern.to_owned()));
        }

        let root = self.finish_group().node;

        Ok((self.tree, root))
    }

    fn position(&self) -> usize {
        self.pattern.len() - self.rest.len()
    }

    /// The part of the pattern from `start` to the unread part.
    fn read_since(&self, start: usize) -> String {
        self.pattern[start..self.position()].to_owned()
    }

    /// Reads one character.
    fn char(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let char = chars.next()?;
        self.rest = chars.as_str();

        Some(char)
    }

    /// Reads `token` if it comes next.
    fn eat(&mut self, token: &str) -> bool {
        let Some(rest) = self.rest.strip_prefix(token) else {
            return false;
        };

        self.rest = rest;

        true
    }

    /// Reads a repetition operator without its suffix `?`.
    fn count(&mut self) -> Option<Count> {
        let count = match self.rest.as_bytes().first()? {
            b'*' => Count::STAR,
            b'+' => Count::PLUS,
            b'?' => Count::OPTIONAL,
            b'{' => return self.braced_count(),
            _ => return None,
        };

        self.rest = &self.rest[1..];

        Some(count)
    }

    /// Reads `{n}`, `{n,}` or `{n,m}`. A brace that starts anything else is a literal.
    fn braced_count(&mut self) -> Option<Count> {
        let (min, rest) = split_number(self.rest.strip_prefix('{')?)?;

        let (max, rest) = match rest.strip_prefix(',') {
            None => (Some(min), rest),
            Some(rest) if rest.starts_with('}') => (None, rest),
            Some(rest) => {
                let (max, rest) = split_number(rest)?;
                (Some(max), rest)
            }
        };

        self.rest = rest.strip_prefix('}')?;

        Some(Count::new(min, max))
    }

    /// Applies the repetition operator that starts at `start` to the last item.
    fn repeat(&mut self, start: usize, count: Count) -> Result<(), SyntaxError> {
        self.eat("?");
        if let Some(previous) = self.repetition {
            return Err(SyntaxError::RepetitionOperator(self.read_since(previous)));
        }

        let largest = count.largest();
        if largest < count.min || largest > MAX_REPETITIONS {
            return Err(SyntaxError::RepetitionSize(self.read_since(start)));
        }

        let Some(item) = self.group.items.pop() else {
            return Err(SyntaxError::RepetitionArgument(self.read_since(start)));
        };

        let repetitions = item.repetitions * largest.max(1);
        if repetitions > MAX_REPETITIONS {
            return Err(SyntaxError::RepetitionSize(self.read_since(start)));
        }

        let node = self.tree.repeat(item.node, count);
        self.group.items.push(Item { node, repetitions });

        Ok(())
    }

    /// Reads anything but a repetition.
    fn parse_item(&mut self) -> Result<(), SyntaxError> {
        if self.rest.starts_with('[') {
            let class = self.bracketed_class()?;
            self.push_class(class);

            return Ok(());
        }

        if self.rest.starts_with('\\') {
            return self.parse_escape();
        }

        if self.rest.starts_with("(?") {
            return self.parse_flags();
        }

        match self.char() {
            Some('(') => self.open_group(self.flags),
            Some('|') => self.finish_branch(),
            Some(')') => {
                let Some(outer) = self.outer.pop() else {
                    return Err(SyntaxError::UnexpectedParenthesis(self.pattern.to_owned()));
                };

                self.flags = self.group.outer_flags;
                let item = self.finish_group();
                self.group = outer;
                self.group.items.push(item);
            }
            Some('^' | '$') => self.push_empty(),
            Some('.') => {
                let mut class = if self.flags.dot_newline {
                    Class::empty()
                } else {
                    Class::from('\n')
                };

                class.negate();
                self.push_class(class);
            }
            Some(char) => self.push_literal(char),
            None => unreachable!("the pattern has a character left"),
        }

        Ok(())
    }

    /// Opens a group with the flags `flags` inside.
    fn open_group(&mut self, flags: Flags) {
        let group = Group {
            outer_flags: self.flags,
            ..Group::default()
        };

        self.flags = flags;
        self.outer.push(mem::replace(&mut self.group, group));
    }

    fn finish_branch(&mut self) {
        let items = mem::take(&mut self.group.items);
        let branch = self.tree.concat(items.iter().map(|item| item.node));
        self.group.branches.push(branch);
        self.group.repetitions = items
            .iter()
            .map(|item| item.repetitions)
            .fold(self.group.repetitions, u32::max);
    }

    /// The current group as one item.
    fn finish_group(&mut self) -> Item {
        self.finish_branch();

        Item {
            node: self.tree.alternation(&self.group.branches),
            repetitions: self.group.repetitions.max(1),
        }
    }

    fn push(&mut self, node: NodeId) {
        self.group.items.push(Item {
            node,
            repetitions: 1,
        });
    }

    fn push_empty(&mut self) {
        let empty = self.tree.empty();
        self.push(empty);
    }

    fn push_class(&mut self, mut class: Class) {
        class.restrict(self.encoding);
        let class = self.tree.class(class);
        self.push(class);
    }

    fn push_literal(&mut self, char: char) {
        let class = self.folded(Class::from(char));
        self.push_class(class);
    }

    fn folded(&self, mut class: Class) -> Class {
        if self.flags.fold_case {
            class.fold_case();
        }

        class
    }

    /// The complement comes after the folding, so that it has no variant of a character that is not in it.
    fn folded_or_negated(&self, class: Class, is_negated: bool) -> Class {
        let mut class = self.folded(class);
        if is_negated {
            class.negate();
        }

        class
    }

    /// Reads `(?P<name>`, `(?flags)` or `(?flags:`.
    fn parse_flags(&mut self) -> Result<(), SyntaxError> {
        let start = self.position();

        if self.eat("(?P<") {
            let Some((name, rest)) = self.rest.split_once('>') else {
                return Err(SyntaxError::GroupName(self.pattern[start..].to_owned()));
            };

            self.rest = rest;
            if name.is_empty() || !name.chars().all(regex_syntax::is_word_character) {
                return Err(SyntaxError::GroupName(self.read_since(start)));
            }

            self.open_group(self.flags);

            return Ok(());
        }

        self.eat("(?");
        let mut flags = self.flags;
        let mut is_set = true;
        let mut needs_flag = false;

        loop {
            match self.char() {
                Some('i') => flags.fold_case = is_set,
                Some('s') => flags.dot_newline = is_set,
                Some('m' | 'U') => {}
                Some('-') if is_set => {
                    is_set = false;
                    needs_flag = true;

                    continue;
                }
                Some(':') if !needs_flag => {
                    self.open_group(flags);
                    return Ok(());
                }
                Some(')') if !needs_flag => {
                    self.flags = flags;
                    return Ok(());
                }
                _ => return Err(SyntaxError::Flags(self.read_since(start))),
            }

            needs_flag = false;
        }
    }

    /// Reads a backslash and what belongs to it outside of a class.
    fn parse_escape(&mut self) -> Result<(), SyntaxError> {
        let mut chars = self.rest.chars();
        chars.next();

        match chars.next() {
            Some('b' | 'B' | 'A' | 'z') => {
                self.rest = chars.as_str();
                self.push_empty();
            }
            Some('C') => {
                self.rest = chars.as_str();
                let any_byte = self.tree.any_byte();
                self.push(any_byte);
            }
            Some('Q') => {
                let rest = chars.as_str();
                let (quoted, rest) = rest.split_once(r"\E").unwrap_or((rest, ""));
                self.rest = rest;
                for char in quoted.chars() {
                    self.push_literal(char);
                }
            }
            _ => {
                if let Some(class) = self.escaped_class()? {
                    self.push_class(class);
                } else {
                    let char = self.escaped_char()?;
                    self.push_literal(char);
                }
            }
        }

        Ok(())
    }

    /// Reads a class such as `[^a-z[:digit:]\s]`.
    fn bracketed_class(&mut self) -> Result<Class, SyntaxError> {
        let start = self.position();
        self.eat("[");
        let is_negated = self.eat("^");
        // A bracket at the start stands for itself.
        let mut items = vec![self.class_item(start)?];

        while !self.eat("]") {
            items.push(self.class_item(start)?);
        }

        let mut class = Class::union(&items);

        if is_negated {
            class.negate();
        }

        Ok(class)
    }

    /// Reads a part of the class that starts at `class_start`.
    fn class_item(&mut self, class_start: usize) -> Result<Class, SyntaxError> {
        if let Some(class) = self.ascii_class()? {
            return Ok(class);
        }

        match self.escaped_class()? {
            Some(class) => Ok(class),
            None => self.class_range(class_start),
        }
    }

    /// Reads a class such as `[:alpha:]` or `[:^alpha:]`. Without a closing `:]` the bracket is a literal.
    fn ascii_class(&mut self) -> Result<Option<Class>, SyntaxError> {
        let start = self.position();
        let Some((name, rest)) = self
            .rest
            .strip_prefix("[:")
            .and_then(|rest| rest.split_once(":]"))
        else {
            return Ok(None);
        };

        self.rest = rest;
        let (name, is_negated) = match name.strip_prefix('^') {
            Some(name) => (name, true),
            None => (name, false),
        };

        match Class::ascii(name) {
            Some(class) => Ok(Some(self.folded_or_negated(class, is_negated))),
            None => Err(SyntaxError::ClassRange(self.read_since(start))),
        }
    }

    /// Reads one character of a class or a range such as `a-z`. The class itself starts at `class_start`.
    fn class_range(&mut self, class_start: usize) -> Result<Class, SyntaxError> {
        let start = self.position();
        let first = self.class_char(class_start)?;
        let is_range =
            self.rest.len() >= 2 && self.rest.starts_with('-') && !self.rest.starts_with("-]");
        let last = if is_range {
            self.eat("-");
            self.class_char(class_start)?
        } else {
            first
        };

        if last < first {
            return Err(SyntaxError::ClassRange(self.read_since(start)));
        }

        Ok(self.folded(Class::range(first, last)))
    }

    fn class_char(&mut self, class_start: usize) -> Result<char, SyntaxError> {
        if self.rest.starts_with('\\') {
            return self.escaped_char();
        }

        self.char()
            .ok_or_else(|| SyntaxError::MissingBracket(self.pattern[class_start..].to_owned()))
    }

    /// Reads `\d`, `\s`, `\w`, `\pN`, `\p{Name}` or one of their complements.
    fn escaped_class(&mut self) -> Result<Option<Class>, SyntaxError> {
        let start = self.position();
        let mut chars = self.rest.chars();
        if chars.next() != Some('\\') {
            return Ok(None);
        }

        let Some(letter) = chars.next() else {
            return Ok(None);
        };

        let is_negated = letter.is_ascii_uppercase();
        let kind = letter.to_ascii_lowercase();

        if kind != 'p' {
            let class = Class::perl(kind).map(|class| self.folded_or_negated(class, is_negated));
            if class.is_some() {
                self.rest = chars.as_str();
            }

            return Ok(class);
        }

        self.rest = chars.as_str();

        let name = if self.eat("{") {
            let Some((name, rest)) = self.rest.split_once('}') else {
                return Err(SyntaxError::ClassRange(self.pattern[start..].to_owned()));
            };

            self.rest = rest;

            name
        } else {
            let len = self.rest.chars().next().map_or(0, char::len_utf8);
            let (name, rest) = self.rest.split_at(len);
            self.rest = rest;

            name
        };

        let (name, is_negated) = match name.strip_prefix('^') {
            Some(name) => (name, !is_negated),
            None => (name, is_negated),
        };

        match Class::unicode(name) {
            Some(class) => Ok(Some(self.folded_or_negated(class, is_negated))),
            None => Err(SyntaxError::ClassRange(self.read_since(start))),
        }
    }

    /// Reads the escape sequence of one character.
    fn escaped_char(&mut self) -> Result<char, SyntaxError> {
        let start = self.position();
        self.eat("\\");
        let Some(char) = self.char() else {
            return Err(SyntaxError::TrailingBackslash);
        };

        let code = match char {
            'a' => Some(0x07),
            'f' => Some(0x0C),
            't' => Some(0x09),
            'n' => Some(0x0A),
            'r' => Some(0x0D),
            'v' => Some(0x0B),
            'x' => self.hexadecimal(),
            '0'..='7' => self.octal(char),
            _ if char.is_ascii() && !char.is_ascii_alphanumeric() => Some(u32::from(char)),
            _ => None,
        };

        code.and_then(char::from_u32)
            .filter(|&char| char <= self.last_char())
            .ok_or_else(|| SyntaxError::Escape(self.read_since(start)))
    }

    /// Reads the rest of an octal number of up to three digits that starts with `first`.
    fn octal(&mut self, first: char) -> Option<u32> {
        let mut code = first.to_digit(8)?;
        let more = self
            .rest
            .bytes()
            .take(2)
            .take_while(|byte| matches!(byte, b'0'..=b'7'))
            .count();

        // One digit other than 0 would be a back reference.
        if more == 0 && code != 0 {
            return None;
        }

        let (digits, rest) = self.rest.split_at(more);
        self.rest = rest;
        for digit in digits.chars() {
            code = 8 * code + digit.to_digit(8)?;
        }

        Some(code)
    }

    /// Reads the digits of `\x7F` or `\x{10FFFF}`.
    fn hexadecimal(&mut self) -> Option<u32> {
        if !self.eat("{") {
            let high = self.char()?;
            let low = self.char()?;

            return Some(16 * high.to_digit(16)? + low.to_digit(16)?);
        }

        let mut code = self.char()?.to_digit(16)?;

        loop {
            match self.char()? {
                '}' => return Some(code),
                digit => code = 16 * code + digit.to_digit(16)?,
            }

            if code > u32::from(self.last_char()) {
                return None;
            }
        }
    }

    /// The largest character that the encoding can express.
    fn last_char(&self) -> char {
        match self.encoding {
            Encoding::Latin1 => '\u{FF}',
            Encoding::Utf8 => char::MAX,
        }
    }
}

/// The syntax tree of `pattern` and its root.
pub(crate) fn parse(pattern: &[u8], encoding: Encoding) -> Result<(Tree, NodeId), RegexError> {
    let pattern = match encoding {
        Encoding::Latin1 => pattern.iter().copied().map(char::from).collect::<String>(),
        Encoding::Utf8 => {
            str::from_utf8(pattern)
                .map(str::to_owned)
                .map_err(|_| RegexError::Syntax {
                    pattern: String::from_utf8_lossy(pattern).into_owned(),
                    error: SyntaxError::Utf8,
                })?
        }
    };

    Parser::new(&pattern, encoding)
        .parse()
        .map_err(|error| RegexError::Syntax { error, pattern })
}

/// Splits a decimal number of at most nine digits without leading zeros from the start of `text`.
fn split_number(text: &str) -> Option<(u32, &str)> {
    let len = text.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, rest) = text.split_at(len);
    if len > 9 || len > 1 && digits.starts_with('0') {
        return None;
    }

    Some((digits.parse().ok()?, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(split_number("12,"), Some((12, ",")));
        assert_eq!(split_number("0}"), Some((0, "}")));
        assert_eq!(split_number("999999999"), Some((999_999_999, "")));
        for text in ["", ",2", "01", "1000000000"] {
            assert_eq!(split_number(text), None, "{text}");
        }
    }

    #[test]
    fn braces() {
        let count = |pattern| Parser::new(pattern, Encoding::Latin1).count();
        assert_eq!(count("{3}"), Some(Count::new(3, Some(3))));
        assert_eq!(count("{3,}"), Some(Count::new(3, None)));
        assert_eq!(count("{3,5}x"), Some(Count::new(3, Some(5))));

        for pattern in ["{", "{}", "{,3}", "{3", "{3,x}", "{ 3}", "{03}"] {
            assert_eq!(count(pattern), None, "{pattern}");
        }
    }

    #[test]
    fn same_trees() {
        let parsed = |pattern: &str| parse(pattern.as_bytes(), Encoding::Latin1).unwrap();
        for (lhs, rhs) in [
            ("(a)", "a"),
            ("a|b", "[ab]"),
            (r"\x61", "a"),
            ("(?i)k", "[kK]"),
            ("^a$", "a"),
        ] {
            let (lhs_tree, lhs_root) = parsed(lhs);
            let (rhs_tree, rhs_root) = parsed(rhs);
            assert_eq!(lhs_tree[lhs_root], rhs_tree[rhs_root], "{lhs} and {rhs}");
        }
    }
}
