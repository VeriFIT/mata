//! Syntax trees of regular expressions, with the sets of characters and the numbers of repetitions in them.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::iter;
use std::ops::Index;

use indexmap::IndexSet;
use mata_types::number;
use regex_syntax::ast::ClassAsciiKind;
use regex_syntax::hir::{self, ClassUnicode, ClassUnicodeRange, HirKind};
use regex_syntax::utf8::{Utf8Range, Utf8Sequence, Utf8Sequences};
use rustc_hash::FxBuildHasher;

use crate::Encoding;

/// The most repetitions that RE2 accepts, also as the product over nested repetitions.
pub(crate) const MAX_REPETITIONS: u32 = 1000;

/// The characters before and after the surrogates.
const AROUND_SURROGATES: (char, char) = ('\u{D7FF}', '\u{E000}');

const CONTINUATION: Utf8Range = bytes(0x80, 0xBF);

/// The encodings of the surrogates, which a complement contains although they are no characters.
const SURROGATES: Utf8Sequence =
    Utf8Sequence::Three([bytes(0xED, 0xED), bytes(0xA0, 0xBF), CONTINUATION]);

/// The encodings of U+0080 to U+10FFFF and of some sequences that encode nothing, which takes few states.
const NON_ASCII: [Utf8Sequence; 3] = [
    Utf8Sequence::Two([bytes(0xC2, 0xDF), CONTINUATION]),
    Utf8Sequence::Three([bytes(0xE0, 0xEF), CONTINUATION, CONTINUATION]),
    Utf8Sequence::Four([bytes(0xF0, 0xF4), CONTINUATION, CONTINUATION, CONTINUATION]),
];

number! {
    /// The number of a node.
    pub(crate) NodeId
}

/// The least and the largest number of copies of a repeated expression, without a limit if `max` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Count {
    pub(crate) min: u32,
    pub(crate) max: Option<u32>,
}

impl Count {
    pub(crate) const NEVER: Count = Count::new(0, Some(0));
    pub(crate) const ONCE: Count = Count::new(1, Some(1));
    pub(crate) const OPTIONAL: Count = Count::new(0, Some(1));
    pub(crate) const STAR: Count = Count::new(0, None);
    pub(crate) const PLUS: Count = Count::new(1, None);

    pub(crate) const fn new(min: u32, max: Option<u32>) -> Count {
        Count { min, max }
    }

    pub(crate) fn is_exact(self) -> bool {
        self.max == Some(self.min)
    }

    /// Whether this is `*`, `+` or `?`.
    pub(crate) fn is_operator(self) -> bool {
        matches!(self, Count::STAR | Count::PLUS | Count::OPTIONAL)
    }

    /// The largest number that braces with this count contain.
    pub(crate) fn largest(self) -> u32 {
        self.max.unwrap_or(self.min)
    }

    /// The count of `x{self}x{other}`, unless it does not fit.
    pub(crate) fn plus(self, other: Count) -> Option<Count> {
        self.combine(other, u32::checked_add)
    }

    /// The smallest and the largest number of copies in `(x{self}){other}`, unless they do not fit.
    pub(crate) fn times(self, other: Count) -> Option<Count> {
        self.combine(other, u32::checked_mul)
    }

    fn combine(self, other: Count, operation: fn(u32, u32) -> Option<u32>) -> Option<Count> {
        let max = match self.max.zip(other.max) {
            Some((lhs, rhs)) => Some(operation(lhs, rhs)?),
            None => None,
        };

        Some(Count::new(operation(self.min, other.min)?, max))
    }
}

/// Writes the count in braces.
impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.max {
            Some(max) if max == self.min => write!(f, "{{{max}}}"),
            Some(max) => write!(f, "{{{},{max}}}", self.min),
            None => write!(f, "{{{},}}", self.min),
        }
    }
}

/// A set of code points, which holds either all surrogates or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Class {
    chars: ClassUnicode,
    has_surrogates: bool,
}

impl Class {
    pub(crate) fn empty() -> Class {
        Class::from(ClassUnicode::empty())
    }

    /// All characters from `first` to `last`.
    pub(crate) fn range(first: char, last: char) -> Class {
        Class {
            chars: ClassUnicode::new([ClassUnicodeRange::new(first, last)]),
            has_surrogates: first <= AROUND_SURROGATES.0 && AROUND_SURROGATES.1 <= last,
        }
    }

    fn all() -> Class {
        Class::range('\0', char::MAX)
    }

    /// The class of `[[:name:]]`.
    pub(crate) fn ascii(name: &str) -> Option<Class> {
        // Without this check, regex-syntax would also read the complement of a class.
        ClassAsciiKind::from_name(name)?;

        regex_syntax_class(&format!("[[:{name}:]]")).map(Class::from)
    }

    /// The class of `\d`, `\s` or `\w` by its letter. Unlike `[[:space:]]`, `\s` has no vertical tab.
    pub(crate) fn perl(letter: char) -> Option<Class> {
        match letter {
            'd' => Class::ascii("digit"),
            's' => Some(Class::of_ranges(&[
                ('\t', '\n'),
                ('\x0C', '\r'),
                (' ', ' '),
            ])),
            'w' => Class::ascii("word"),
            _ => None,
        }
    }

    /// The class of `\p{name}`, a general category, a script or `Any`.
    pub(crate) fn unicode(name: &str) -> Option<Class> {
        let class = match name {
            "Any" => return Some(Class::all()),
            "C" => regex_syntax_class(r"[\p{gc=Cc}\p{gc=Cf}\p{gc=Co}]")?,
            "Cs" => ClassUnicode::empty(),
            _ if !name.starts_with(|first: char| first.is_ascii_uppercase()) => return None,
            _ if name.len() <= 2 => regex_syntax_class(&format!(r"\p{{gc={name}}}"))?,
            _ => regex_syntax_class(&format!(r"\p{{sc={name}}}"))?,
        };

        Some(Class {
            has_surrogates: matches!(name, "C" | "Cs"),
            ..Class::from(class)
        })
    }

    fn of_ranges(ranges: &[(char, char)]) -> Class {
        let ranges = ranges
            .iter()
            .map(|&(first, last)| ClassUnicodeRange::new(first, last));

        Class::from(ClassUnicode::new(ranges))
    }

    /// All characters of `classes`.
    pub(crate) fn union<'c>(classes: impl IntoIterator<Item = &'c Class>) -> Class {
        let classes = classes.into_iter().collect::<Vec<_>>();
        let ranges = classes.iter().flat_map(|class| class.chars.iter().copied());
        let mut chars = ClassUnicode::new(ranges);

        // Two ranges between which there are only surrogates have to be one. `ClassUnicode` keeps them apart, but then
        // its `negate` takes the characters at both ends for the gap between them.
        let (before, after) = AROUND_SURROGATES;
        let are_apart = chars
            .ranges()
            .array_windows()
            .any(|[lhs, rhs]| lhs.end() == before && rhs.start() == after);

        if are_apart {
            chars.push(ClassUnicodeRange::new(before, after));
        }

        Class {
            chars,
            has_surrogates: classes.iter().any(|class| class.has_surrogates),
        }
    }

    pub(crate) fn negate(&mut self) {
        self.chars.negate();
        self.has_surrogates = !self.has_surrogates;
    }

    /// Adds every character that differs from one of the class only in its case.
    pub(crate) fn fold_case(&mut self) {
        self.chars.case_fold_simple();
    }

    /// Drops the characters that `encoding` cannot express.
    pub(crate) fn restrict(&mut self, encoding: Encoding) {
        if encoding == Encoding::Latin1 {
            self.chars.intersect(&Class::range('\0', '\u{FF}').chars);
            self.has_surrogates = false;
        }
    }

    /// The encodings of the class in increasing order. The first ranges of two of them are equal or disjoint.
    pub(crate) fn encodings(&self, encoding: Encoding) -> Vec<Utf8Sequence> {
        let ranges = self.chars.iter().map(|range| (range.start(), range.end()));

        match encoding {
            Encoding::Latin1 => ranges
                .filter_map(|(first, last)| {
                    Some((u8::try_from(first).ok()?, u8::try_from(last).ok()?))
                })
                .map(|(first, last)| Utf8Sequence::One(bytes(first, last)))
                .collect(),
            Encoding::Utf8 => {
                let mut sequences = Vec::new();

                for (first, last) in ranges {
                    if self.has_surrogates && first <= '\u{80}' && last == char::MAX {
                        if first < '\u{80}' {
                            sequences.extend(Utf8Sequences::new(first, '\x7F'));
                        }

                        sequences.extend(NON_ASCII);

                        return sequences;
                    }

                    sequences.extend(Utf8Sequences::new(first, last));
                }

                if self.has_surrogates {
                    sequences.push(SURROGATES);
                    sequences.sort_unstable();
                }

                sequences
            }
        }
    }
}

impl From<ClassUnicode> for Class {
    fn from(chars: ClassUnicode) -> Class {
        Class {
            chars,
            has_surrogates: false,
        }
    }
}

impl From<char> for Class {
    fn from(char: char) -> Class {
        Class::range(char, char)
    }
}

impl Hash for Class {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for range in self.chars.iter() {
            (range.start(), range.end()).hash(state);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Node {
    /// Any byte, also in the middle of a UTF-8 sequence.
    AnyByte,
    /// One character.
    Class(Class),
    /// The empty word if there are no items.
    Concat(Vec<NodeId>),
    Alternation(Vec<NodeId>),
    Repeat(NodeId, Count),
}

/// The nodes of a syntax tree, where equal subtrees are stored once, so comparing two of them is comparing their ids.
///
/// The constructors simplify as they build, since every element that disappears here saves states later. All of them
/// preserve the language, and the stack does not limit how deep a pattern is nested.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    nodes: IndexSet<Node, FxBuildHasher>,
}

impl Index<NodeId> for Tree {
    type Output = Node;

    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }
}

/// The items that a branch concatenates.
#[derive(Debug)]
struct Branch<'a> {
    items: &'a [NodeId],
    /// How many of them the next branch starts with, too.
    shared: usize,
}

impl Tree {
    pub(crate) fn any_byte(&mut self) -> NodeId {
        self.insert(Node::AnyByte)
    }

    pub(crate) fn class(&mut self, class: Class) -> NodeId {
        self.insert(Node::Class(class))
    }

    pub(crate) fn empty(&mut self) -> NodeId {
        self.insert(Node::Concat(Vec::new()))
    }

    /// The concatenation of `items`, where `x*x` becomes `x+` and so on.
    pub(crate) fn concat(&mut self, items: impl IntoIterator<Item = NodeId>) -> NodeId {
        let mut counted: Vec<(NodeId, Count)> = Vec::new();

        for item in items {
            let (node, count) = match &self[item] {
                Node::Concat(items) if items.is_empty() => continue,
                &Node::Repeat(node, count) => (node, count),
                _ => (item, Count::ONCE),
            };

            match counted.last_mut() {
                // Two plain items stay apart to keep the prefix that they share with another branch.
                Some((last, sum))
                    if *last == node
                        && (*sum, count) != (Count::ONCE, Count::ONCE)
                        && let Some(total) = sum.plus(count) =>
                {
                    *sum = total;
                }
                _ => counted.push((node, count)),
            }
        }

        let items = counted
            .into_iter()
            .map(|(node, count)| self.repeat(node, count))
            .collect::<Vec<_>>();

        match items[..] {
            [item] => item,
            _ => self.insert(Node::Concat(items)),
        }
    }

    /// `node` repeated `count` times, where `(x+)?` becomes `x*` and so on.
    pub(crate) fn repeat(&mut self, node: NodeId, count: Count) -> NodeId {
        if count == Count::ONCE || node == self.empty() {
            return node;
        }

        if count.max == Some(0) {
            return self.empty();
        }

        if let Node::Repeat(inner, inner_count) = self[node]
            && inner_count.is_operator()
            && count.is_operator()
            && let Some(count) = inner_count.times(count)
        {
            return self.insert(Node::Repeat(inner, count));
        }

        self.insert(Node::Repeat(node, count))
    }

    /// The union of `branches`. Neighbours share their common prefix, `abc|abd|xy` becomes `ab[cd]|xy`.
    pub(crate) fn alternation(&mut self, branches: &[NodeId]) -> NodeId {
        if let [branch] = branches {
            return *branch;
        }

        let items = branches
            .iter()
            .map(|&branch| self.items(branch))
            .collect::<Vec<_>>();

        let shared = items
            .array_windows()
            .map(|[lhs, rhs]| common_prefix(lhs, rhs))
            .chain([0]);

        let branches = iter::zip(&items, shared)
            .map(|(items, shared)| Branch { items, shared })
            .collect::<Vec<_>>();

        self.factored(&branches, 0)
    }

    /// The union of what follows after the first `start` items of each branch.
    ///
    /// Each call inside of another one has a longer prefix and fewer branches. So with `n` items in all branches, fewer
    /// than `sqrt(2 * n)` calls are nested.
    fn factored(&mut self, branches: &[Branch<'_>], start: usize) -> NodeId {
        let mut factored = Vec::new();

        for group in branches.chunk_by(|branch, _| branch.shared > start) {
            let (last, others) = group.split_last().expect("a group is not empty");
            let end = others.iter().map(|branch| branch.shared).min();
            let tail = end.map(|end| self.factored(group, end));
            let prefix = &last.items[start..end.unwrap_or(last.items.len())];

            factored.push(self.concat(prefix.iter().copied().chain(tail)));
        }

        self.union(&factored)
    }

    /// The union of `branches`, where neighbouring classes become one class.
    fn union(&mut self, branches: &[NodeId]) -> NodeId {
        let is_class = |&node: &NodeId| self.as_class(node).is_some();
        let groups = branches
            .chunk_by(|lhs, rhs| is_class(lhs) && is_class(rhs))
            .collect::<Vec<_>>();

        let mut merged = Vec::with_capacity(groups.len());

        for group in groups {
            merged.push(if let [branch] = group {
                *branch
            } else {
                let class = Class::union(group.iter().filter_map(|&node| self.as_class(node)));
                self.class(class)
            });
        }

        merged.dedup();

        match merged[..] {
            [branch] => branch,
            _ => self.insert(Node::Alternation(merged)),
        }
    }

    fn as_class(&self, node: NodeId) -> Option<&Class> {
        match &self[node] {
            Node::Class(class) => Some(class),
            _ => None,
        }
    }

    /// The items that `node` concatenates, itself if it is not a concatenation.
    fn items(&self, node: NodeId) -> Vec<NodeId> {
        let mut items = Vec::new();
        let mut stack = vec![node];

        while let Some(node) = stack.pop() {
            match &self[node] {
                Node::Concat(inner) => stack.extend(inner.iter().rev()),
                _ => items.push(node),
            }
        }

        items
    }

    fn insert(&mut self, node: Node) -> NodeId {
        NodeId::from(self.nodes.insert_full(node).0)
    }
}

/// The number of items that both lists start with.
pub(crate) fn common_prefix<T: PartialEq>(lhs: &[T], rhs: &[T]) -> usize {
    iter::zip(lhs, rhs)
        .take_while(|(lhs, rhs)| lhs == rhs)
        .count()
}

const fn bytes(start: u8, end: u8) -> Utf8Range {
    Utf8Range { start, end }
}

/// The class that regex-syntax reads from `pattern`, if it knows all names in it.
fn regex_syntax_class(pattern: &str) -> Option<ClassUnicode> {
    match regex_syntax::parse(pattern).ok()?.into_kind() {
        HirKind::Class(hir::Class::Unicode(class)) => Some(class),
        // A class of one character arrives as the literal of that character.
        HirKind::Literal(literal) => {
            let chars = str::from_utf8(&literal.0).ok()?.chars();

            Some(ClassUnicode::new(
                chars.map(|char| ClassUnicodeRange::new(char, char)),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters<const N: usize>(tree: &mut Tree, letters: [char; N]) -> [NodeId; N] {
        letters.map(|letter| tree.class(Class::from(letter)))
    }

    #[test]
    fn neighbouring_repetitions() {
        let mut tree = Tree::default();
        let [a, b] = letters(&mut tree, ['a', 'b']);
        let star = tree.repeat(a, Count::STAR);
        let plus = tree.repeat(a, Count::PLUS);
        assert_eq!(tree.concat([star, star]), star);
        assert_eq!(tree.concat([star, a]), plus);
        assert_ne!(tree.concat([star, b, a]), tree.concat([star, a, b]));

        let shorter = tree.repeat(a, Count::new(2, Some(3)));
        let longer = tree.repeat(a, Count::new(2, Some(4)));
        let option = tree.repeat(a, Count::OPTIONAL);
        assert_eq!(tree.concat([shorter, option]), longer);
    }

    #[test]
    fn nested_repetitions() {
        let mut tree = Tree::default();
        let [a] = letters(&mut tree, ['a']);
        let star = tree.repeat(a, Count::STAR);
        let plus = tree.repeat(a, Count::PLUS);
        assert_eq!(tree.repeat(plus, Count::OPTIONAL), star);
        assert_eq!(tree.repeat(star, Count::PLUS), star);
        assert_eq!(tree.repeat(plus, Count::PLUS), plus);

        let pair = Count::new(2, Some(2));
        let pairs = tree.repeat(a, pair);
        assert_ne!(tree.repeat(pairs, Count::STAR), star);
    }

    #[test]
    fn empty_repetitions() {
        let mut tree = Tree::default();
        let [a] = letters(&mut tree, ['a']);
        let empty = tree.empty();
        assert_eq!(tree.repeat(empty, Count::STAR), empty);
        assert_eq!(tree.repeat(a, Count::new(0, Some(0))), empty);
        assert_eq!(tree.concat([empty, a, empty]), a);
    }

    #[test]
    fn common_prefixes() {
        let mut tree = Tree::default();
        let nodes = letters(&mut tree, ['a', 'b', 'c', 'd', 'x']);
        let mut word = |word: &[usize]| tree.concat(word.iter().map(|&index| nodes[index]));
        let branches = [
            word(&[0, 1, 2]),
            word(&[0, 1, 3]),
            word(&[0, 4]),
            word(&[4]),
        ];
        let factored = tree.alternation(&branches);

        let c_or_d = tree.class(Class::range('c', 'd'));
        let after_a = tree.concat([nodes[1], c_or_d]);
        let after_a = tree.union(&[after_a, nodes[4]]);
        let with_a = tree.concat([nodes[0], after_a]);
        assert_eq!(factored, tree.union(&[with_a, nodes[4]]));
    }

    #[test]
    fn equal_and_single_branches() {
        let mut tree = Tree::default();
        let [a, b] = letters(&mut tree, ['a', 'b']);
        let ab = tree.concat([a, b]);
        assert_eq!(tree.alternation(&[ab]), ab);
        assert_eq!(tree.alternation(&[ab, ab]), ab);
        assert_eq!(
            tree.alternation(&[a, b]),
            tree.class(Class::range('a', 'b'))
        );
    }

    #[test]
    fn sums_and_products() {
        let (two, from_three) = (Count::new(2, Some(2)), Count::new(3, None));

        assert_eq!(two.plus(Count::OPTIONAL), Some(Count::new(2, Some(3))));
        assert_eq!(two.plus(from_three), Some(Count::new(5, None)));
        assert_eq!(two.times(from_three), Some(Count::new(6, None)));
        assert_eq!(Count::OPTIONAL.times(two), Some(Count::new(0, Some(2))));

        let huge = Count::new(1, Some(u32::MAX));
        assert_eq!(huge.plus(Count::ONCE), None);
        assert_eq!(huge.times(two), None);
    }

    #[test]
    fn braces() {
        assert_eq!(Count::new(2, Some(2)).to_string(), "{2}");
        assert_eq!(Count::new(3, None).to_string(), "{3,}");
        assert_eq!(Count::new(2, Some(5)).to_string(), "{2,5}");
    }

    #[test]
    fn ascii_classes() {
        let space = Class::of_ranges(&[('\t', '\r'), (' ', ' ')]);
        let word = Class::of_ranges(&[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')]);

        assert_eq!(Class::ascii("space"), Some(space));
        assert_eq!(Class::ascii("word"), Some(word));

        for unknown in ["^space", "Space", "spaces", ""] {
            assert_eq!(Class::ascii(unknown), None);
        }
    }

    fn around_surrogates() -> Class {
        let (before, after) = AROUND_SURROGATES;
        Class::union([&Class::from(before), &Class::from(after)])
    }

    #[test]
    fn negation_around_surrogates() {
        let mut class = around_surrogates();
        class.negate();
        assert!(class.has_surrogates);

        for char in ['\u{D7FF}', '\u{E000}'] {
            assert!(
                class
                    .chars
                    .iter()
                    .all(|range| !(range.start()..=range.end()).contains(&char))
            );
        }

        class.negate();
        assert_eq!(class, around_surrogates());
    }

    #[test]
    fn latin1_encodings() {
        let mut class = Class::range('b', '\u{17F}');
        class.restrict(Encoding::Latin1);

        assert_eq!(
            class.encodings(Encoding::Latin1),
            [Utf8Sequence::One(bytes(b'b', 0xFF))]
        );
    }

    #[test]
    fn utf8_encodings() {
        assert_eq!(
            Class::from('\u{E9}').encodings(Encoding::Utf8),
            [Utf8Sequence::Two([bytes(0xC3, 0xC3), bytes(0xA9, 0xA9)])]
        );

        let mut rest = Class::from('a');
        rest.negate();
        let ascii = [bytes(0, b'`'), bytes(b'b', 0x7F)].map(Utf8Sequence::One);
        assert_eq!(
            rest.encodings(Encoding::Utf8),
            [ascii.as_slice(), &NON_ASCII].concat()
        );
    }

    #[test]
    fn order_of_encodings() {
        let mut class = Class::from('\u{800}');
        class.negate();
        let encodings = class.encodings(Encoding::Utf8);

        assert!(encodings.contains(&SURROGATES));
        assert!(encodings.is_sorted());
    }

    #[test]
    fn unicode_names() {
        for name in ["Any", "L", "Lu", "Greek", "C", "Cs"] {
            assert!(Class::unicode(name).is_some(), "{name}");
        }

        for name in ["", "greek", "l", "Letter", "Nope", "gc=L"] {
            assert_eq!(Class::unicode(name), None, "{name}");
        }
    }

    #[test]
    fn folding() {
        let mut class = Class::from('k');
        class.fold_case();

        assert_eq!(
            class,
            Class::of_ranges(&[('K', 'K'), ('k', 'k'), ('\u{212A}', '\u{212A}')])
        );
    }
}
