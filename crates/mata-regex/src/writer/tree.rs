//! Regular expressions whose equal parts are the same node, and their two notations.
//!
//! An expression names its operands by their ids, so it takes space for its different parts only, not for all of its
//! text. A node knows how long its text is.
//!
//! Nothing here is recursive, since a long concatenation can be as deep as it is long.

use std::fmt::{self, Write as _};
use std::range::RangeInclusive;

use indexmap::IndexMap;
use mata_types::number;
use rustc_hash::FxBuildHasher;

use super::{Regex, SmtLib};
use crate::tree::{Count, MAX_REPETITIONS};

/// A class without characters, as the syntax has nothing for the empty language.
pub(super) const EMPTY_LANGUAGE: &str = r"[^\s\S]";

/// The characters with a meaning of their own in and outside of a class. No others are escaped, since an escaped
/// ordinary character has a meaning in some dialects, as the word boundary `\<`.
const RESERVED_IN_CLASS: &str = r"\]^-[";
const RESERVED: &str = r"\.[](){}*+?|^$";

pub(super) type CharRange = RangeInclusive<char>;

number! {
    /// The number of a node. Operands have smaller numbers than the expression they are in.
    pub(super) ExprId
}

impl ExprId {
    /// The empty word, which every tree has.
    pub(super) const EPSILON: ExprId = ExprId(0);
}

/// What a node stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Expr {
    /// The empty word.
    Epsilon,
    /// One character. The ranges are in order and do not touch.
    Chars(Box<[CharRange]>),
    /// At least two expressions in a row.
    Concat(Box<[ExprId]>),
    /// One of at least two expressions.
    Union(Box<[ExprId]>),
    Repeat(ExprId, Count),
}

/// How a repetition is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepeatForm {
    /// As `x{2,5}`.
    Braces,
    /// As `xxx?x?x?`, some copies without and some with an operator.
    Copies {
        plain: u32,
        marked: u32,
        operator: char,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ExprNode {
    /// Whether the empty word matches.
    pub(super) is_nullable: bool,
    /// The largest product of the numbers in the braces of nested repetitions.
    copies: u32,
    /// The number of characters in the text of the node. It stops at the largest number.
    pub(super) text_len: u64,
}

#[derive(Clone, Debug)]
pub(super) struct ExprTree {
    nodes: IndexMap<Expr, ExprNode, FxBuildHasher>,
    /// The number of operands of all concatenations and unions.
    pub(super) num_operands: usize,
}

impl ExprTree {
    pub(super) fn new() -> ExprTree {
        let mut tree = ExprTree {
            nodes: IndexMap::default(),
            num_operands: 0,
        };
        tree.insert(Expr::Epsilon);

        tree
    }

    /// The largest character of all classes.
    pub(super) fn max_char(&self) -> Option<char> {
        let classes = self.nodes.keys().filter_map(|expr| match expr {
            Expr::Chars(ranges) => Some(ranges),
            _ => None,
        });

        classes.flatten().map(|range| range.last).max()
    }

    #[inline]
    pub(super) fn expr(&self, node: ExprId) -> &Expr {
        let (expr, _) = self
            .nodes
            .get_index(node.index())
            .expect("the number is one of a node");

        expr
    }

    #[inline]
    pub(super) fn node(&self, node: ExprId) -> &ExprNode {
        &self.nodes[node.index()]
    }

    /// What `node` repeats and how often, if it is a repetition.
    #[inline]
    pub(super) fn repetition(&self, node: ExprId) -> Option<(ExprId, Count)> {
        match *self.expr(node) {
            Expr::Repeat(body, count) => Some((body, count)),
            _ => None,
        }
    }

    fn is_union(&self, node: ExprId) -> bool {
        matches!(self.expr(node), Expr::Union(_))
    }

    pub(super) fn is_chars(&self, node: ExprId) -> bool {
        matches!(self.expr(node), Expr::Chars(_))
    }

    /// The node of `expr`, a new one unless the tree has it.
    pub(super) fn insert(&mut self, expr: Expr) -> ExprId {
        if let Some(index) = self.nodes.get_index_of(&expr) {
            return ExprId::from(index);
        }

        let (is_nullable, copies, text_len) = match &expr {
            Expr::Epsilon => (true, 1, 2),
            Expr::Chars(ranges) => {
                let text = fmt::from_fn(|f| write_class(ranges, f)).to_string();
                (false, 1, text.len() as u64)
            }
            Expr::Concat(operands) => (
                operands.iter().all(|&node| self.node(node).is_nullable),
                self.max_copies(operands),
                operands
                    .iter()
                    .map(|&node| self.len_in_concat(node))
                    .fold(0, u64::saturating_add),
            ),
            Expr::Union(operands) => (
                operands.iter().any(|&node| self.node(node).is_nullable),
                self.max_copies(operands),
                operands
                    .iter()
                    .map(|&node| self.node(node).text_len)
                    .fold(operands.len() as u64 - 1, u64::saturating_add),
            ),
            &Expr::Repeat(node, count) => {
                let (form, text_len) = self.repeat_form(node, count);
                let written = match form {
                    RepeatForm::Braces => count.largest(),
                    RepeatForm::Copies { .. } => 1,
                };

                (
                    count.min == 0 || self.node(node).is_nullable,
                    self.node(node).copies * written,
                    text_len,
                )
            }
        };

        if let Expr::Concat(operands) | Expr::Union(operands) = &expr {
            self.num_operands += operands.len();
        }

        let node = ExprNode {
            is_nullable,
            copies,
            text_len,
        };
        let (index, _) = self.nodes.insert_full(expr, node);

        ExprId::from(index)
    }

    fn max_copies(&self, operands: &[ExprId]) -> u32 {
        operands
            .iter()
            .map(|&node| self.node(node).copies)
            .fold(1, u32::max)
    }

    fn len_in_concat(&self, node: ExprId) -> u64 {
        let parentheses = if self.is_union(node) { 2 } else { 0 };
        self.node(node).text_len.saturating_add(parentheses)
    }

    /// The shortest way to write `node` with `count` that RE2 accepts, and its length.
    pub(super) fn repeat_form(&self, node: ExprId, count: Count) -> (RepeatForm, u64) {
        let (plain, marked, operator) = match count {
            Count { min: 0, max: None } => (0, 1, '*'),
            Count { min, max: None } => (min - 1, 1, '+'),
            Count {
                min,
                max: Some(max),
            } => (min, max - min, '?'),
        };

        let parentheses = if self.is_chars(node) { 0 } else { 2 };
        let operand_len = self.node(node).text_len.saturating_add(parentheses);
        let marked_len = operand_len
            .saturating_add(1)
            .saturating_mul(u64::from(marked));

        let copies = RepeatForm::Copies {
            plain,
            marked,
            operator,
        };
        let copies_len = self
            .len_in_concat(node)
            .saturating_mul(u64::from(plain))
            .saturating_add(marked_len);

        if count.is_operator() || count.largest() > MAX_REPETITIONS / self.node(node).copies {
            return (copies, copies_len);
        }

        let braces_len = operand_len.saturating_add(count.to_string().len() as u64);

        if braces_len <= copies_len {
            (RepeatForm::Braces, braces_len)
        } else {
            (copies, copies_len)
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Part {
    Node(ExprId),
    Char(char),
    Braces(Count),
}

/// Writes the expression in the RE2 syntax.
impl fmt::Display for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(root) = self.root else {
            return f.write_str(EMPTY_LANGUAGE);
        };

        // The parts that are still to be written, the next one last.
        let mut rest = vec![Part::Node(root)];

        while let Some(part) = rest.pop() {
            match part {
                Part::Node(node) => write_node(&self.tree, node, &mut rest, f)?,
                Part::Char(char) => f.write_char(char)?,
                Part::Braces(count) => count.fmt(f)?,
            }
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Term {
    Node(ExprId),
    Text(&'static str),
}

impl fmt::Display for SmtLib<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(root) = self.0.root else {
            return f.write_str("re.none");
        };

        // The parts that are still to be written, the next one last.
        let mut rest = vec![Term::Node(root)];

        while let Some(term) = rest.pop() {
            match term {
                Term::Node(node) => write_term(&self.0.tree, node, &mut rest, f)?,
                Term::Text(text) => f.write_str(text)?,
            }
        }

        Ok(())
    }
}

fn write_node(
    tree: &ExprTree,
    node: ExprId,
    rest: &mut Vec<Part>,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match tree.expr(node) {
        Expr::Epsilon => f.write_str("()")?,
        Expr::Chars(ranges) => write_class(ranges, f)?,
        Expr::Concat(operands) => {
            for &operand in operands.iter().rev() {
                push_operand(rest, operand, tree.is_union(operand));
            }
        }
        Expr::Union(operands) => {
            for (index, &operand) in operands.iter().enumerate().rev() {
                rest.push(Part::Node(operand));
                if index > 0 {
                    rest.push(Part::Char('|'));
                }
            }
        }
        &Expr::Repeat(operand, count) => {
            let (plain, marked, mark) = match tree.repeat_form(operand, count).0 {
                RepeatForm::Braces => (0, 1, Part::Braces(count)),
                RepeatForm::Copies {
                    plain,
                    marked,
                    operator,
                } => (plain, marked, Part::Char(operator)),
            };

            for _ in 0..marked {
                rest.push(mark);
                push_operand(rest, operand, !tree.is_chars(operand));
            }

            for _ in 0..plain {
                push_operand(rest, operand, tree.is_union(operand));
            }
        }
    }

    Ok(())
}

fn push_operand(rest: &mut Vec<Part>, operand: ExprId, in_parentheses: bool) {
    if in_parentheses {
        rest.extend([Part::Char(')'), Part::Node(operand), Part::Char('(')]);
    } else {
        rest.push(Part::Node(operand));
    }
}

/// Writes one character out of `ranges`, a single one without brackets.
fn write_class(ranges: &[CharRange], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let [range] = ranges
        && range.start == range.last
    {
        return write_char(range.start, RESERVED, f);
    }

    f.write_char('[')?;

    for range in ranges {
        write_char(range.start, RESERVED_IN_CLASS, f)?;

        if u32::from(range.last) > u32::from(range.start) + 1 {
            f.write_char('-')?;
        }

        if range.last > range.start {
            write_char(range.last, RESERVED_IN_CLASS, f)?;
        }
    }

    f.write_char(']')
}

fn write_char(char: char, reserved: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match char {
        '\t' => f.write_str(r"\t"),
        '\n' => f.write_str(r"\n"),
        '\x0B' => f.write_str(r"\v"),
        '\x0C' => f.write_str(r"\f"),
        '\r' => f.write_str(r"\r"),
        '\u{100}'.. => write!(f, r"\x{{{:X}}}", u32::from(char)),
        '\0'..' ' | '\x7F'.. => write!(f, r"\x{:02X}", u32::from(char)),
        _ => {
            if reserved.contains(char) {
                f.write_char('\\')?;
            }

            f.write_char(char)
        }
    }
}

fn write_term(
    tree: &ExprTree,
    node: ExprId,
    rest: &mut Vec<Term>,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match tree.expr(node) {
        Expr::Epsilon => f.write_str(r#"(str.to_re "")"#),
        Expr::Chars(ranges) if ranges.len() == 1 => write_smtlib_range(ranges[0], f),
        Expr::Chars(ranges) => {
            f.write_str("(re.union")?;

            for &range in ranges {
                f.write_char(' ')?;
                write_smtlib_range(range, f)?;
            }

            f.write_char(')')
        }
        Expr::Concat(operands) => {
            push_operands(rest, operands);
            f.write_str("(re.++ ")
        }
        Expr::Union(operands) => {
            push_operands(rest, operands);
            f.write_str("(re.union ")
        }
        &Expr::Repeat(node, Count { min, max: None }) if min > 1 => {
            rest.extend([
                Term::Text("))"),
                Term::Node(node),
                Term::Text(") (re.* "),
                Term::Node(node),
            ]);

            write!(f, "(re.++ ((_ re.^ {min}) ")
        }
        &Expr::Repeat(node, count) => {
            rest.extend([Term::Text(")"), Term::Node(node)]);

            match count {
                Count::STAR => f.write_str("(re.* "),
                Count::PLUS => f.write_str("(re.+ "),
                Count::OPTIONAL => f.write_str("(re.opt "),
                Count {
                    min,
                    max: Some(max),
                } if min != max => write!(f, "((_ re.loop {min} {max}) "),
                Count { min, .. } => write!(f, "((_ re.^ {min}) "),
            }
        }
    }
}

fn push_operands(rest: &mut Vec<Term>, operands: &[ExprId]) {
    rest.push(Term::Text(")"));

    for (index, &operand) in operands.iter().enumerate().rev() {
        rest.push(Term::Node(operand));
        if index > 0 {
            rest.push(Term::Text(" "));
        }
    }
}

fn write_smtlib_range(range: CharRange, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if range.start == range.last {
        f.write_str("(str.to_re ")?;
    } else {
        f.write_str("(re.range ")?;
        write_smtlib_string(range.start, f)?;
        f.write_char(' ')?;
    }

    write_smtlib_string(range.last, f)?;

    f.write_char(')')
}

/// Writes a string literal of one character.
fn write_smtlib_string(char: char, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match char {
        '"' => f.write_str(r#""""""#),
        ' '..='~' if char != '\\' => write!(f, r#""{char}""#),
        _ => write!(f, r#""\u{{{:X}}}""#, u32::from(char)),
    }
}
