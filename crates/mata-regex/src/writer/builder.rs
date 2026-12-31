//! Building regular expressions, with a few cheap rules or with all rules, which make them shorter at a cost that grows
//! with their size.

use std::slice;

use super::ToRegexError;
use super::tree::{CharRange, Expr, ExprId, ExprTree, RepeatForm};
use crate::tree::{Count, common_prefix};

/// The most nodes and joined transitions of one conversion.
const WORK_BUDGET: usize = 2_000_000;

/// The most operands of polished expressions, as every prefix of a long concatenation has all its operands anew.
const MAX_POLISHED_OPERANDS: usize = 2_000_000;

/// How deep unions may be nested in each other before nothing is moved out of them any more.
const MAX_DEPTH: usize = 128;

/// How much the constructors simplify what they build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    /// A few rules, each at a constant cost.
    Fast,
    /// All rules. Concatenations and unions are flat, unions are sorted and have no empty word among their operands.
    Polished,
}

/// An end of a concatenation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Front,
    Back,
}

impl End {
    /// The factors with those at this end first. A second call restores their order.
    fn first(self, mut factors: Vec<ExprId>) -> Vec<ExprId> {
        if self == End::Back {
            factors.reverse();
        }

        factors
    }
}

/// Adds expressions to a tree in which no two nodes are equal.
#[derive(Debug)]
pub(super) struct Builder {
    pub(super) tree: ExprTree,
    style: Style,
    work: usize,
}

impl Builder {
    pub(super) fn new(style: Style) -> Builder {
        Builder {
            tree: ExprTree::new(),
            style,
            work: 0,
        }
    }

    /// Uses up one unit of the budget.
    pub(super) fn charge(&mut self) -> Result<(), ToRegexError> {
        if self.work == WORK_BUDGET {
            return Err(ToRegexError::WorkBudget);
        }

        self.work += 1;

        Ok(())
    }

    /// One character out of `ranges`, of which there is at least one.
    pub(super) fn chars(&mut self, mut ranges: Vec<CharRange>) -> Result<ExprId, ToRegexError> {
        ranges.sort_unstable_by_key(|range| range.start);
        ranges.dedup_by(|next, range| {
            let is_joined = u32::from(next.start) <= u32::from(range.last) + 1;

            if is_joined {
                range.last = range.last.max(next.last);
            }

            is_joined
        });

        self.insert(Expr::Chars(ranges.into()))
    }

    pub(super) fn concat(
        &mut self,
        mut lhs: ExprId,
        mut rhs: ExprId,
    ) -> Result<ExprId, ToRegexError> {
        if lhs == ExprId::EPSILON {
            return Ok(rhs);
        }

        if rhs == ExprId::EPSILON {
            return Ok(lhs);
        }

        if self.style == Style::Polished {
            return self.polished_concat(&[self.factors(&lhs), self.factors(&rhs)].concat());
        }

        // An expression next to its star is a plus, also if it is the nearest part of the other operand.
        loop {
            if let Some(node) = self.beside_star(lhs, rhs) {
                return self.repeat(node, Count::PLUS);
            }

            if let [first, rest] = *self.factors(&rhs)
                && let Some(node) = self.beside_star(lhs, first)
            {
                lhs = self.repeat(node, Count::PLUS)?;
                rhs = rest;
            } else if let [rest, last] = *self.factors(&lhs)
                && let Some(node) = self.beside_star(last, rhs)
            {
                rhs = self.repeat(node, Count::PLUS)?;
                lhs = rest;
            } else {
                return self.insert(Expr::Concat([lhs, rhs].into()));
            }
        }
    }

    pub(super) fn alternate(&mut self, lhs: ExprId, rhs: ExprId) -> Result<ExprId, ToRegexError> {
        if lhs == rhs {
            return Ok(lhs);
        }

        if self.style == Style::Polished {
            return self.polished_union([self.branches(&lhs), self.branches(&rhs)].concat(), 0);
        }

        match (self.tree.expr(lhs), self.tree.expr(rhs)) {
            (Expr::Epsilon, _) => self.repeat(rhs, Count::OPTIONAL),
            (_, Expr::Epsilon) => self.repeat(lhs, Count::OPTIONAL),
            (Expr::Chars(left), Expr::Chars(right)) => {
                let ranges = [&left[..], right].concat();
                self.chars(ranges)
            }
            _ => self.insert(Expr::Union([lhs.min(rhs), lhs.max(rhs)].into())),
        }
    }

    pub(super) fn repeat(
        &mut self,
        node: ExprId,
        mut count: Count,
    ) -> Result<ExprId, ToRegexError> {
        if node == ExprId::EPSILON || count.max == Some(0) {
            return Ok(ExprId::EPSILON);
        }

        if self.tree.node(node).is_nullable {
            count.min = 0;
        }

        if count == Count::ONCE || count.max == Some(1) && self.tree.node(node).is_nullable {
            return Ok(node);
        }

        if let Some((inner, inner_count)) = self.tree.repetition(node) {
            // Without a gap between the possible numbers of copies, one count is enough.
            let has_no_gap = inner_count.min <= 1
                || inner_count.max.is_none() && count.min >= 1
                || inner_count.is_exact() && count.is_exact();

            if has_no_gap && let Some(count) = inner_count.times(count) {
                return self.repeat(inner, count);
            }
        }

        self.insert(Expr::Repeat(node, count))
    }

    /// The node of `expr`, a new one unless the tree has it.
    fn insert(&mut self, expr: Expr) -> Result<ExprId, ToRegexError> {
        if let (Style::Polished, Expr::Concat(operands) | Expr::Union(operands)) =
            (self.style, &expr)
            && self.tree.num_operands + operands.len() > MAX_POLISHED_OPERANDS
        {
            return Err(ToRegexError::WorkBudget);
        }

        self.charge()?;

        Ok(self.tree.insert(expr))
    }

    /// If one of the two is the star of the other, this other one.
    fn beside_star(&self, lhs: ExprId, rhs: ExprId) -> Option<ExprId> {
        [(lhs, rhs), (rhs, lhs)]
            .into_iter()
            .find(|&(node, star)| self.tree.repetition(star) == Some((node, Count::STAR)))
            .map(|(node, _)| node)
    }

    /// The ranges of a class.
    fn ranges(&self, node: ExprId) -> &[CharRange] {
        match self.tree.expr(node) {
            Expr::Chars(ranges) => ranges,
            _ => unreachable!("the node is a class"),
        }
    }

    /// The expressions that `node` is the concatenation of.
    fn factors<'a>(&'a self, node: &'a ExprId) -> &'a [ExprId] {
        match self.tree.expr(*node) {
            Expr::Epsilon => &[],
            Expr::Concat(factors) => factors,
            _ => slice::from_ref(node),
        }
    }

    /// The expressions that `node` is the union of.
    fn branches<'a>(&'a self, node: &'a ExprId) -> &'a [ExprId] {
        match self.tree.expr(*node) {
            Expr::Union(branches) => branches,
            _ => slice::from_ref(node),
        }
    }
}

impl Builder {
    /// The concatenation of `factors`, none of which is the empty word or a concatenation.
    fn polished_concat(&mut self, factors: &[ExprId]) -> Result<ExprId, ToRegexError> {
        let factors = self.join_repetitions(factors)?;
        let factors = self.absorb_copies(factors)?;

        match factors[..] {
            [] => Ok(ExprId::EPSILON),
            [factor] => Ok(factor),
            _ => self.insert(Expr::Concat(factors.into())),
        }
    }

    /// Joins the repetitions of the same expression in a row, as `aa*`, which is `a+`. Without a repetition among them,
    /// equal factors become one only if that is written with braces, as `aaaa`, which is `a{4}`.
    fn join_repetitions(&mut self, factors: &[ExprId]) -> Result<Vec<ExprId>, ToRegexError> {
        let counted = factors
            .iter()
            .map(|&factor| (factor, self.counted(factor)))
            .collect::<Vec<_>>();

        let mut joined = Vec::with_capacity(factors.len());

        for run in counted.chunk_by(|(_, (lhs, _)), (_, (rhs, _))| lhs == rhs) {
            let (_, (base, _)) = run[0];
            let has_repetition = run.iter().any(|&(factor, _)| factor != base);
            let total = run
                .iter()
                .try_fold(Count::NEVER, |total, &(_, (_, count))| total.plus(count));

            if run.len() > 1
                && let Some(total) = total
                && (has_repetition || self.tree.repeat_form(base, total).0 == RepeatForm::Braces)
            {
                joined.push(self.repeat(base, total)?);
            } else {
                joined.extend(run.iter().map(|&(factor, _)| factor));
            }
        }

        Ok(joined)
    }

    /// Joins repeated concatenations with the copies of them on both sides, as `ab(ab)*`, which is `(ab)+`.
    fn absorb_copies(&mut self, mut factors: Vec<ExprId>) -> Result<Vec<ExprId>, ToRegexError> {
        let mut index = 0;

        while index < factors.len() {
            if let Some((body, count)) = self.tree.repetition(factors[index])
                && let Expr::Concat(copy) = self.tree.expr(body)
                && let Some(count) = count.plus(Count::ONCE)
            {
                let copies = if factors[..index].ends_with(copy) {
                    Some(index - copy.len()..index + 1)
                } else if factors[index + 1..].starts_with(copy) {
                    Some(index..index + 1 + copy.len())
                } else {
                    None
                };

                if let Some(copies) = copies {
                    index = copies.start;
                    factors.splice(copies, [self.repeat(body, count)?]);

                    continue;
                }
            }

            index += 1;
        }

        Ok(factors)
    }

    /// The union of `branches`, none of which is a union, inside of `depth` others.
    fn polished_union(
        &mut self,
        branches: Vec<ExprId>,
        depth: usize,
    ) -> Result<ExprId, ToRegexError> {
        let is_optional = branches.contains(&ExprId::EPSILON);
        let (classes, mut branches) = branches
            .into_iter()
            .filter(|&branch| branch != ExprId::EPSILON)
            .partition::<Vec<_>, _>(|&branch| self.tree.is_chars(branch));

        // Two classes are one, as `a|b`, which is `[ab]`.
        if let [class] = classes[..] {
            branches.push(class);
        } else if !classes.is_empty() {
            let ranges = classes.iter().flat_map(|&class| self.ranges(class));
            let ranges = ranges.copied().collect();
            branches.push(self.chars(ranges)?);
        }

        branches.sort_unstable();
        branches.dedup();

        for end in [End::Front, End::Back] {
            if depth < MAX_DEPTH
                && let Some(mut factored) = self.factor_out(&branches, end, depth)?
            {
                factored.extend(is_optional.then_some(ExprId::EPSILON));
                return self.polished_union(factored, depth + 1);
            }
        }

        let node = match branches[..] {
            [] => ExprId::EPSILON,
            [branch] => branch,
            _ => self.insert(Expr::Union(branches.into()))?,
        };

        if is_optional {
            self.repeat(node, Count::OPTIONAL)
        } else {
            Ok(node)
        }
    }

    /// The branches after moving what several of them have in common at `end` out of the union, as in `ab|ac`, which is
    /// `a[bc]`. Nothing if no two branches have something in common there.
    fn factor_out(
        &mut self,
        branches: &[ExprId],
        end: End,
        depth: usize,
    ) -> Result<Option<Vec<ExprId>>, ToRegexError> {
        let mut branches = branches
            .iter()
            .map(|branch| end.first(self.factors(branch).to_vec()))
            .collect::<Vec<_>>();

        branches.sort_by_key(|factors| factors[0]);

        if branches.is_sorted_by(|lhs, rhs| lhs[0] < rhs[0]) {
            return Ok(None);
        }

        let mut factored = Vec::with_capacity(branches.len());

        for group in branches.chunk_by(|lhs, rhs| lhs[0] == rhs[0]) {
            let first = &group[0];
            let num_common = group
                .iter()
                .map(|other| common_prefix(first, other))
                .fold(first.len(), usize::min);

            let rests = group
                .iter()
                .map(|factors| self.polished_concat(&end.first(factors[num_common..].to_vec())))
                .collect::<Result<_, _>>()?;

            let rest = self.polished_union(rests, depth + 1)?;
            let mut factors = first[..num_common].to_vec();
            factors.extend(end.first(self.factors(&rest).to_vec()));
            factored.push(self.polished_concat(&end.first(factors))?);
        }

        Ok(Some(factored))
    }

    /// What `node` repeats and how often, or `node` itself once.
    fn counted(&self, node: ExprId) -> (ExprId, Count) {
        self.tree.repetition(node).unwrap_or((node, Count::ONCE))
    }
}

#[cfg(test)]
mod tests {
    use regex_syntax::ast::parse::Parser;
    use regex_syntax::ast::{Ast, ClassSet, ClassSetItem, RepetitionKind, RepetitionRange};

    use super::*;
    use crate::writer::Regex;

    /// Builds the expression as `pattern` says.
    fn build(builder: &mut Builder, ast: &Ast) -> ExprId {
        match ast {
            Ast::Empty(_) => ExprId::EPSILON,
            Ast::Literal(literal) => builder.chars(vec![(literal.c..=literal.c).into()]).unwrap(),
            Ast::ClassBracketed(class) => {
                let ClassSet::Item(item) = &class.kind else {
                    panic!("no set operations");
                };

                let items = match item {
                    ClassSetItem::Union(union) => &union.items[..],
                    item => slice::from_ref(item),
                };

                let ranges = items
                    .iter()
                    .map(|item| match item {
                        ClassSetItem::Literal(literal) => (literal.c..=literal.c).into(),
                        ClassSetItem::Range(range) => (range.start.c..=range.end.c).into(),
                        item => panic!("{item:?}"),
                    })
                    .collect();

                builder.chars(ranges).unwrap()
            }
            Ast::Group(group) => build(builder, &group.ast),
            Ast::Concat(concat) => concat.asts.iter().fold(ExprId::EPSILON, |lhs, ast| {
                let rhs = build(builder, ast);
                builder.concat(lhs, rhs).unwrap()
            }),
            Ast::Alternation(alternation) => alternation
                .asts
                .iter()
                .map(|ast| build(builder, ast))
                .collect::<Vec<_>>()
                .into_iter()
                .reduce(|lhs, rhs| builder.alternate(lhs, rhs).unwrap())
                .unwrap(),
            Ast::Repetition(repetition) => {
                let node = build(builder, &repetition.ast);

                let count = match repetition.op.kind {
                    RepetitionKind::ZeroOrOne => Count::OPTIONAL,
                    RepetitionKind::ZeroOrMore => Count::STAR,
                    RepetitionKind::OneOrMore => Count::PLUS,
                    RepetitionKind::Range(RepetitionRange::Exactly(count)) => {
                        Count::new(count, Some(count))
                    }
                    RepetitionKind::Range(RepetitionRange::AtLeast(min)) => Count::new(min, None),
                    RepetitionKind::Range(RepetitionRange::Bounded(min, max)) => {
                        Count::new(min, Some(max))
                    }
                };

                builder.repeat(node, count).unwrap()
            }
            ast => panic!("{ast:?}"),
        }
    }

    /// Checks that the expression built as each pattern says is no longer than the equal one beside it.
    fn assert_texts(style: Style, cases: &[(&str, &str)]) {
        for (pattern, text) in cases {
            let mut builder = Builder::new(style);
            let root = build(&mut builder, &Parser::new().parse(pattern).unwrap());

            let regex = Regex {
                tree: builder.tree,
                root: Some(root),
            };

            let built = regex.to_string();
            assert_eq!(regex.text_len(), built.len() as u64);
            assert!(built.len() <= text.len(), "{built} for {pattern}");

            let [built_nfa, nfa] = [&built, *text].map(|text| crate::parse(text).unwrap());
            assert!(built_nfa.is_equivalent_to(&nfa), "{built} for {pattern}");
        }
    }

    #[test]
    fn fast_rules() {
        assert_texts(
            Style::Fast,
            &[
                ("()a()", "a"),
                ("aa*", "a+"),
                ("a*a", "a+"),
                ("a(a*b)", "a+b"),
                ("a*(ab)", "a+b"),
                ("(ba)a*", "ba+"),
                ("(ba*)a", "ba+"),
                ("a|a", "a"),
                ("()|a", "a?"),
                ("a|()", "a?"),
                ("[ad]|[bf]", "[abdf]"),
                ("ab|c", "ab|c"),
                ("c|(ab)", "c|ab"),
                ("a|ab", "a|ab"),
                ("(a?)*", "a*"),
                ("(a?b?)?", "a?b?"),
                ("(a?b?)+", "(a?b?)*"),
                ("(a{2}){3}", "a{6}"),
                ("(a{2}){2,3}", "(aa){2,3}"),
                ("(a{2,}){3}", "a{6,}"),
                ("(a{2,})*", "(aa+)*"),
                ("(a{0,2}){3}", "a{0,6}"),
                ("(a|bc)d", "(a|bc)d"),
                ("(a|bc)*", "(a|bc)*"),
                ("(ab){2}", "abab"),
                ("(ab){3}", "ababab"),
                ("(ab){4}", "(ab){4}"),
                ("a{2}", "aa"),
                ("a{4}", "a{4}"),
                ("a{1,2}", "aa?"),
                ("a{2,}", "aa+"),
                ("a{4,}", "a{4,}"),
                (
                    "(((a{10}b){10}c){10}d){2}",
                    "((a{10}b){10}c){10}d((a{10}b){10}c){10}d",
                ),
            ],
        );
    }

    #[test]
    fn polished_concatenations() {
        assert_texts(
            Style::Polished,
            &[
                // A repeated concatenation next to its copy.
                ("abab(ab)*", "ab(ab)+"),
                ("ababab(ab)*", "(ab){3,}"),
                ("ab(ab)*", "(ab)+"),
                ("(ab)*ab", "(ab)+"),
                ("cab(ab)*d", "c(ab)+d"),
                ("ab(ab)*ab", "ab(ab)+"),
                // Repetitions of the same expression.
                ("a?a*", "a*"),
                ("a+a", "aa+"),
                ("a+a+", "aa+"),
                ("a{2,3}a{4}", "a{6,7}"),
                // Runs of the same factor.
                ("aaaa", "a{4}"),
                ("aaa", "aaa"),
                ("[ab][ab][ab]c", "[ab]{3}c"),
                ("(ab|c)(ab|c)", "(ab|c){2}"),
            ],
        );
    }

    #[test]
    fn polished_unions() {
        assert_texts(
            Style::Polished,
            &[
                ("a|(b|())", "a|b?"),
                ("a|bc|[d-f]", "bc|[ad-f]"),
                ("ab|c|ab", "ab|c"),
                // Common ends.
                ("ab|ac", "a[bc]"),
                ("ba|ca", "[bc]a"),
                ("abc|abd|aef", "a(ef|b[cd])"),
                ("abc|ab", "abc?"),
                ("cab|ab", "c?ab"),
                ("aabcd|abcd", "aa?bcd"),
                ("ab|ac|()", "(a[bc])?"),
            ],
        );
    }

    /// More words than unions may be nested, each of which starts with the one before it.
    #[test]
    fn nested_prefixes() {
        let words = (0..2 * MAX_DEPTH)
            .map(|len| "ab".repeat(len))
            .collect::<Vec<_>>();

        let mut builder = Builder::new(Style::Polished);
        let branches = words
            .iter()
            .map(|word| build(&mut builder, &Parser::new().parse(word).unwrap()))
            .collect();

        let union = builder.polished_union(branches, 0).unwrap();
        let regex = Regex {
            tree: builder.tree,
            root: Some(union),
        };

        let nfa = crate::parse(regex.to_string()).unwrap();

        for word in &words {
            assert!(nfa.accepts(word.bytes()));
            assert!(!nfa.accepts(format!("{word}a").bytes()));
        }
    }
}
