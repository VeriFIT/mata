//! Boolean formulas over states, nodes and symbols.
//!
//! A formula is a list of nodes in which every operator comes after its operands. Each node has the size of the formula
//! that ends with it, so a part of a formula is a slice of the list. [`FormulaReader`] keeps the operators that still
//! wait for their right operand on a stack. Nothing here is recursive, so any depth of parentheses is fine.

use std::borrow::Cow;
use std::fmt;
use std::mem;
use std::ops::Range;

use super::ParseError;

/// An operator of a [`Formula`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operator {
    /// Negation, `!`.
    Not,
    /// Conjunction, `&`.
    And,
    /// Disjunction, `|`.
    Or,
}

impl Operator {
    const fn num_operands(self) -> usize {
        match self {
            Operator::Not => 1,
            Operator::And | Operator::Or => 2,
        }
    }

    /// How the operator is written.
    const fn as_str(self) -> &'static str {
        match self {
            Operator::Not => "!",
            Operator::And => "&",
            Operator::Or => "|",
        }
    }

    /// Whether this operator, read after `left`, ends the operand on the right of `left`.
    const fn is_ending(self, left: Operator) -> bool {
        match self {
            Operator::Not => false,
            Operator::And => matches!(left, Operator::Not),
            Operator::Or => true,
        }
    }
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What an [`Operand`] stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperandKind {
    /// A state.
    State,
    /// A node.
    Node,
    /// A symbol, or a variable of a symbol that is a vector of bits.
    Symbol,
    /// The constant `\true`.
    True,
    /// The constant `\false`.
    False,
    /// An operator or a parenthesis where the source state of a transition should be.
    Syntax,
}

/// What a token is recognized as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Recognized {
    pub(super) kind: OperandKind,
    /// Whether the first character of the token only marks the kind.
    pub(super) is_marked: bool,
}

impl Recognized {
    /// The name in `token`, which was recognized as this.
    pub(super) fn name(self, token: &str) -> &str {
        // Every marker is one byte long.
        &token[usize::from(self.is_marked)..]
    }
}

/// An operand of a [`Formula`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Operand<'a> {
    token: Cow<'a, str>,
    recognized: Recognized,
}

impl<'a> Operand<'a> {
    /// The operand `token`, which has no marker.
    #[must_use]
    pub fn new(token: impl Into<Cow<'a, str>>, kind: OperandKind) -> Operand<'a> {
        let recognized = Recognized {
            kind,
            is_marked: false,
        };

        Operand::recognized(token.into(), recognized)
    }

    /// The operand `token`, which was recognized as `recognized`.
    pub(super) const fn recognized(token: Cow<'a, str>, recognized: Recognized) -> Operand<'a> {
        Operand { token, recognized }
    }

    /// What the operand stands for.
    #[must_use]
    pub const fn kind(&self) -> OperandKind {
        self.recognized.kind
    }

    /// The token that the operand was read from, with its marker.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The name, which is the token without its marker.
    #[must_use]
    pub fn name(&self) -> &str {
        self.recognized.name(&self.token)
    }

    pub(super) fn into_owned(self) -> Operand<'static> {
        Operand {
            token: self.token.into_owned().into(),
            recognized: self.recognized,
        }
    }
}

/// An operand or an operator of a [`Formula`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Node<'a> {
    /// An operand.
    Operand(Operand<'a>),
    /// An operator.
    Operator(Operator),
}

/// What a token is in a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Operand(Recognized),
    Operator(Operator),
    Opening,
    Closing,
}

/// A node with the size of the formula that it is the root of.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SizedNode<'a> {
    node: Node<'a>,
    size: u32,
}

/// A [`Formula`] or a part of it that is a formula itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormulaRef<'f, 'a> {
    /// The nodes in postfix order, never empty.
    nodes: &'f [SizedNode<'a>],
}

/// The root of a formula with the formulas below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Root<'f, 'a> {
    /// A single operand.
    Operand(&'f Operand<'a>),
    /// The negation of a formula.
    Not(FormulaRef<'f, 'a>),
    /// The conjunction of two formulas.
    And(FormulaRef<'f, 'a>, FormulaRef<'f, 'a>),
    /// The disjunction of two formulas.
    Or(FormulaRef<'f, 'a>, FormulaRef<'f, 'a>),
}

impl<'f, 'a> FormulaRef<'f, 'a> {
    /// The root.
    #[must_use]
    pub fn root(self) -> Root<'f, 'a> {
        let [below @ .., root] = self.nodes else {
            unreachable!("a formula has at least one node");
        };

        match &root.node {
            Node::Operand(operand) => Root::Operand(operand),
            Node::Operator(Operator::Not) => Root::Not(FormulaRef { nodes: below }),
            Node::Operator(operator) => {
                let rhs_size = below[below.len() - 1].size as usize;
                let (lhs, rhs) = below.split_at(below.len() - rhs_size);

                let lhs = FormulaRef { nodes: lhs };
                let rhs = FormulaRef { nodes: rhs };

                if *operator == Operator::And {
                    Root::And(lhs, rhs)
                } else {
                    Root::Or(lhs, rhs)
                }
            }
        }
    }

    /// The operand if the formula is a single one.
    #[must_use]
    pub fn as_operand(self) -> Option<&'f Operand<'a>> {
        match self.root() {
            Root::Operand(operand) => Some(operand),
            Root::Not(_) | Root::And(..) | Root::Or(..) => None,
        }
    }

    /// The name of the operand or the operator at the root.
    #[doc(hidden)]
    #[must_use]
    pub fn root_name(self) -> &'f str {
        match self.root() {
            Root::Operand(operand) => operand.name(),
            Root::Not(_) => Operator::Not.as_str(),
            Root::And(..) => Operator::And.as_str(),
            Root::Or(..) => Operator::Or.as_str(),
        }
    }

    /// The nodes in postfix order, every operator after its operands.
    pub fn postfix(self) -> impl ExactSizeIterator<Item = &'f Node<'a>> {
        self.nodes.iter().map(|sized| &sized.node)
    }

    /// The operands from left to right.
    pub fn operands(self) -> impl Iterator<Item = &'f Operand<'a>> {
        self.postfix().filter_map(|node| match node {
            Node::Operand(operand) => Some(operand),
            Node::Operator(_) => None,
        })
    }

    fn is_binary(self) -> bool {
        matches!(self.root(), Root::And(..) | Root::Or(..))
    }
}

/// Prints the tokens of the operands and the operators between them, with parentheses around the operands of
/// operators that are not single operands.
impl fmt::Display for FormulaRef<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        enum Piece<'f, 'a> {
            Text(&'static str),
            Formula(FormulaRef<'f, 'a>),
        }

        // A stack instead of recursion, which a deep formula would exhaust.
        let mut pieces = vec![Piece::Formula(*self)];
        let push_operand = |pieces: &mut Vec<_>, operand, is_parenthesized| {
            if is_parenthesized {
                pieces.extend([Piece::Text(")"), Piece::Formula(operand), Piece::Text("(")]);
            } else {
                pieces.push(Piece::Formula(operand));
            }
        };

        while let Some(piece) = pieces.pop() {
            let (lhs, operator, rhs) = match piece {
                Piece::Text(text) => {
                    f.write_str(text)?;
                    continue;
                }
                Piece::Formula(formula) => match formula.root() {
                    Root::Operand(operand) => {
                        f.write_str(operand.token())?;
                        continue;
                    }
                    Root::Not(operand) => {
                        f.write_str("!")?;
                        push_operand(&mut pieces, operand, operand.as_operand().is_none());

                        continue;
                    }
                    Root::And(lhs, rhs) => (lhs, " & ", rhs),
                    Root::Or(lhs, rhs) => (lhs, " | ", rhs),
                },
            };

            push_operand(&mut pieces, rhs, rhs.is_binary());
            pieces.push(Piece::Text(operator));
            push_operand(&mut pieces, lhs, lhs.is_binary());
        }

        Ok(())
    }
}

/// A Boolean formula over [operands](Operand).
///
/// Everything about its structure is in [`FormulaRef`], a view of the formula or of a part of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Formula<'a> {
    /// The nodes in postfix order, never empty.
    nodes: Vec<SizedNode<'a>>,
}

impl<'a> Formula<'a> {
    /// The formula with the nodes `nodes` in postfix order, every operator after its operands. `None` if there are
    /// none.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if an operator lacks an operand or an operand an operator.
    #[doc(hidden)]
    pub fn from_postfix(
        nodes: impl IntoIterator<Item = Node<'a>>,
    ) -> Result<Option<Formula<'a>>, ParseError> {
        let nodes = nodes.into_iter();
        let mut reader = FormulaReader::new();
        reader.reserve(nodes.size_hint().0);

        for node in nodes {
            match node {
                Node::Operand(operand) => reader.push_operand(operand),
                Node::Operator(operator) => {
                    reader.push_operator(operator, operator.as_str().into());
                }
            }
        }

        reader.finish()
    }

    /// The view of the whole formula.
    #[must_use]
    pub fn view(&self) -> FormulaRef<'_, 'a> {
        FormulaRef { nodes: &self.nodes }
    }

    /// The conjunction of `lhs` and `rhs`.
    #[doc(hidden)]
    #[must_use]
    pub fn conjunction(lhs: Operand<'a>, rhs: Operand<'a>) -> Formula<'a> {
        let mut formula = Formula {
            nodes: Vec::with_capacity(3),
        };
        formula.push(Node::Operand(lhs));
        formula.push(Node::Operand(rhs));
        formula.push(Node::Operator(Operator::And));

        formula
    }

    pub(super) fn into_owned(self) -> Formula<'static> {
        let nodes = self.nodes.into_iter().map(|node| SizedNode {
            node: match node.node {
                Node::Operand(operand) => Node::Operand(operand.into_owned()),
                Node::Operator(operator) => Node::Operator(operator),
            },
            size: node.size,
        });

        Formula {
            nodes: nodes.collect(),
        }
    }

    /// Appends `node`, whose operands are the last formulas.
    fn push(&mut self, node: Node<'a>) {
        let num_operands = match node {
            Node::Operand(_) => 0,
            Node::Operator(operator) => operator.num_operands(),
        };

        let mut size = 1;
        for _ in 0..num_operands {
            size += self.nodes[self.nodes.len() - size as usize].size;
        }

        self.nodes.push(SizedNode { node, size });
    }
}

impl fmt::Display for Formula<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.view().fmt(f)
    }
}

/// An operator whose right operand is being read, or an open parenthesis.
#[derive(Clone, Debug)]
enum Open<'a> {
    /// The operator with its token.
    Operator(Operator, Cow<'a, str>),
    Parenthesis,
}

/// Reads formulas token by token.
///
/// The operators are moved behind their operands. An operator without its operands is reported at the end, after the
/// errors of all tokens.
#[derive(Debug)]
pub(super) struct FormulaReader<'a> {
    formula: Formula<'a>,
    /// The number of formulas read so far that no operator joins yet.
    num_formulas: usize,
    open: Vec<Open<'a>>,
    /// The first operator without its operands, or the first misplaced parenthesis.
    error: Option<ParseError>,
}

impl<'a> FormulaReader<'a> {
    pub(super) const fn new() -> FormulaReader<'a> {
        FormulaReader {
            formula: Formula { nodes: Vec::new() },
            num_formulas: 0,
            open: Vec::new(),
            error: None,
        }
    }

    /// Makes room for a formula of `num_nodes` nodes, which saves growing it step by step.
    pub(super) fn reserve(&mut self, num_nodes: usize) {
        self.formula.nodes.reserve_exact(num_nodes);
    }

    /// Reads the next token of a formula, whose name is `name`.
    pub(super) fn read(&mut self, name: Cow<'a, str>, item: Item) -> Result<(), ParseError> {
        match item {
            Item::Operand(recognized) => self.push_operand(Operand::recognized(name, recognized)),
            Item::Operator(operator) => {
                self.close_operators(|left| operator.is_ending(left));
                self.open.push(Open::Operator(operator, name));
            }
            Item::Opening => self.open.push(Open::Parenthesis),
            Item::Closing => {
                self.close_operators(|_| true);
                // Only the opening parenthesis can be on top now.
                self.open.pop().ok_or(ParseError::UnmatchedClosing)?;
            }
        }

        Ok(())
    }

    /// Ends the formula that is being read.
    pub(super) fn close(&mut self) -> Result<(), ParseError> {
        self.close_operators(|_| true);

        if self.open.is_empty() {
            Ok(())
        } else {
            Err(ParseError::UnmatchedOpening)
        }
    }

    pub(super) fn push_operand(&mut self, operand: Operand<'a>) {
        self.formula.push(Node::Operand(operand));
        self.num_formulas += 1;
    }

    /// Appends a token that does not belong to the formula before it.
    pub(super) fn push(&mut self, name: Cow<'a, str>, item: Item) {
        match item {
            Item::Operand(recognized) => self.push_operand(Operand::recognized(name, recognized)),
            Item::Operator(operator) => self.push_operator(operator, name),
            Item::Opening | Item::Closing => {
                let token = name.into_owned();
                self.error
                    .get_or_insert(ParseError::UnexpectedToken { token });
            }
        }
    }

    /// Appends `operator` with the name `name`. Its operands are the last formulas.
    pub(super) fn push_operator(&mut self, operator: Operator, name: Cow<'a, str>) {
        if self.num_formulas >= operator.num_operands() {
            self.formula.push(Node::Operator(operator));
            self.num_formulas -= operator.num_operands() - 1;

            return;
        }

        self.error.get_or_insert_with(|| match operator {
            Operator::Not => ParseError::MissingOperand,
            Operator::And | Operator::Or => ParseError::MissingOperands {
                operator: name.into_owned(),
            },
        });
    }

    /// Whether the last two formulas are not joined by an operator.
    pub(super) const fn has_two_formulas(&self) -> bool {
        self.num_formulas == 2
    }

    /// Takes the formula out. `None` if there were no tokens.
    pub(super) fn finish(&mut self) -> Result<Option<Formula<'a>>, ParseError> {
        self.end()?;
        let nodes = mem::take(&mut self.formula.nodes);

        Ok((!nodes.is_empty()).then_some(Formula { nodes }))
    }

    /// Ends the formula and returns the number of the nodes so far. The next formula follows it in the same memory.
    pub(super) fn end(&mut self) -> Result<usize, ParseError> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }

        if self.num_formulas > 1 {
            return Err(ParseError::MissingOperator);
        }

        self.num_formulas = 0;

        Ok(self.formula.nodes.len())
    }

    /// The formula with the nodes in `range`, which is over.
    pub(super) fn formula(&self, range: Range<usize>) -> FormulaRef<'_, 'a> {
        FormulaRef {
            nodes: &self.formula.nodes[range],
        }
    }

    /// Appends open operators, from the last one on up to a parenthesis or one that is not `is_ended`.
    fn close_operators(&mut self, is_ended: impl Fn(Operator) -> bool) {
        let is_closed = |open: &mut Open<'_>| matches!(open, Open::Operator(operator, _) if is_ended(*operator));

        while let Some(Open::Operator(operator, name)) = self.open.pop_if(is_closed) {
            self.push_operator(operator, name);
        }
    }
}
