//! Formulas in conjunctive normal form.

use std::fmt;
use std::ops::{Neg, Range};

use mata_types::collections::slices::Slices;

use crate::MinimizationError;

/// What solvers can decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Logic {
    /// Formulas without quantifiers.
    Sat,
    /// Formulas in which some of the variables are quantified universally.
    Qbf,
}

/// Prints `SAT` or `QBF`.
impl fmt::Display for Logic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Logic::Sat => "SAT",
            Logic::Qbf => "QBF",
        })
    }
}

/// A variable or its negation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Literal(i32);

impl Literal {
    /// The literal with this number in the DIMACS format, or `None` for 0 and the smallest number.
    #[must_use]
    pub fn new(number: i32) -> Option<Literal> {
        (number != 0 && number != i32::MIN).then_some(Literal(number))
    }

    /// The number of the variable, from 1 on.
    #[must_use]
    pub fn variable(self) -> usize {
        self.0.unsigned_abs() as usize
    }

    /// Whether this is a variable and not its negation.
    #[must_use]
    pub fn is_positive(self) -> bool {
        self.0 > 0
    }
}

/// The negation.
impl Neg for Literal {
    type Output = Literal;

    fn neg(self) -> Literal {
        Literal(-self.0)
    }
}

/// Prints the number of the variable, with a minus if it is negated.
impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The values of the variables of a formula.
///
/// The variables that no literal is about are false.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    /// The value of each variable. Number 0 is not used.
    values: Vec<bool>,
}

impl Model {
    pub(crate) fn is_true(&self, literal: Literal) -> bool {
        let value = self.values.get(literal.variable()).copied();
        value.unwrap_or(false) == literal.is_positive()
    }
}

/// The model in which these literals are true.
impl FromIterator<Literal> for Model {
    fn from_iter<I: IntoIterator<Item = Literal>>(literals: I) -> Model {
        let mut model = Model::default();
        model.extend(literals);

        model
    }
}

/// Makes these literals true.
impl Extend<Literal> for Model {
    fn extend<I: IntoIterator<Item = Literal>>(&mut self, literals: I) {
        for literal in literals {
            let variable = literal.variable();

            if variable >= self.values.len() {
                self.values.resize(variable + 1, false);
            }

            self.values[variable] = literal.is_positive();
        }
    }
}

/// The part of the prefix that a variable is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// Variables whose values are read from the solver.
    Outer,
    /// Universally quantified variables.
    Universal,
    /// Variables that depend on the universal ones.
    Inner,
}

/// New variables in rows of the same length.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Table {
    first: i32,
    num_columns: usize,
}

impl Table {
    pub(crate) fn get(self, row: usize, column: usize) -> Literal {
        let offset = i32::try_from(row * self.num_columns + column)
            .expect("the numbers of all variables fit");

        Literal(self.first + offset)
    }

    pub(crate) fn row(self, row: usize) -> impl Iterator<Item = Literal> + Clone {
        (0..self.num_columns).map(move |column| self.get(row, column))
    }
}

/// A conjunction of clauses, which are disjunctions of literals.
///
/// It is printed in the DIMACS format, or in the QDIMACS format for [`Qbf`](Logic::Qbf).
#[derive(Clone, Debug)]
pub struct Formula {
    logic: Logic,
    num_variables: i32,
    /// Which variables are in which block, in order.
    blocks: Vec<(Block, Range<i32>)>,
    clauses: Slices<Literal>,
}

impl Formula {
    pub(crate) fn new(logic: Logic) -> Formula {
        Formula {
            logic,
            num_variables: 0,
            blocks: Vec::new(),
            clauses: Slices::new(),
        }
    }

    /// What a solver has to be able to decide for this formula.
    #[must_use]
    pub fn logic(&self) -> Logic {
        self.logic
    }

    /// The number of variables, which are numbered from 1 on.
    #[must_use]
    pub fn num_variables(&self) -> usize {
        self.num_variables.unsigned_abs() as usize
    }

    /// The disjunctions that have to be true.
    pub fn clauses(&self) -> impl ExactSizeIterator<Item = &[Literal]> + Clone {
        self.clauses.iter()
    }

    /// The variables of the prefix that are quantified universally, in order. All others are existential, and those
    /// before the first universal one do not depend on it.
    pub fn universal_variables(&self) -> impl Iterator<Item = Literal> + '_ {
        self.variables(Block::Universal)
    }

    fn variables(&self, block: Block) -> impl Iterator<Item = Literal> + '_ {
        self.blocks
            .iter()
            .filter(move |(other, _)| *other == block)
            .flat_map(|(_, variables)| variables.clone().map(Literal))
    }

    /// Adds variables in rows.
    pub(crate) fn add_variables(
        &mut self,
        num_rows: usize,
        num_columns: usize,
        block: Block,
    ) -> Result<Table, MinimizationError> {
        let first = self.num_variables;
        // One number less than fit, since the ranges end behind the last variable.
        self.num_variables = num_rows
            .checked_mul(num_columns)
            .and_then(|count| i32::try_from(count).ok())
            .and_then(|count| first.checked_add(count))
            .filter(|&count| count < i32::MAX)
            .ok_or(MinimizationError::TooManyVariables)?;

        if self.num_variables > first {
            self.blocks.push((block, first + 1..self.num_variables + 1));
        }

        Ok(Table {
            first: first + 1,
            num_columns,
        })
    }

    pub(crate) fn add_clause(&mut self, literals: impl IntoIterator<Item = Literal>) {
        self.clauses.push(literals);
    }

    fn write_block(
        f: &mut fmt::Formatter<'_>,
        quantifier: char,
        variables: impl Iterator<Item = Literal>,
    ) -> fmt::Result {
        write!(f, "{quantifier}")?;

        for variable in variables {
            write!(f, " {variable}")?;
        }

        f.write_str(" 0\n")
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let num_clauses = self.clauses.num_slices();
        writeln!(f, "p cnf {} {num_clauses}", self.num_variables)?;

        if self.logic == Logic::Qbf {
            let outer = self.variables(Block::Outer);
            let inner = self.variables(Block::Inner);

            // Two existential blocks next to each other have to be one.
            if self.universal_variables().next().is_none() {
                Formula::write_block(f, 'e', outer.chain(inner))?;
            } else {
                Formula::write_block(f, 'e', outer)?;
                Formula::write_block(f, 'a', self.universal_variables())?;
                Formula::write_block(f, 'e', inner)?;
            }
        }

        for clause in self.clauses() {
            for literal in clause {
                write!(f, "{literal} ")?;
            }

            f.write_str("0\n")?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_formulas() {
        let mut formula = Formula::new(Logic::Qbf);
        let outer = formula.add_variables(1, 2, Block::Outer).unwrap();
        formula.add_clause([outer.get(0, 0), -outer.get(0, 1)]);
        let inner = formula.add_variables(1, 1, Block::Inner).unwrap();
        formula.add_clause([inner.get(0, 0)]);
        assert_eq!(formula.to_string(), "p cnf 3 2\ne 1 2 3 0\n1 -2 0\n3 0\n");

        formula.add_variables(1, 2, Block::Universal).unwrap();
        formula.add_variables(2, 1, Block::Inner).unwrap();
        formula.add_variables(1, 0, Block::Outer).unwrap();
        formula.add_clause([]);
        assert_eq!(
            formula.to_string(),
            "p cnf 7 3\ne 1 2 0\na 4 5 0\ne 3 6 7 0\n1 -2 0\n3 0\n0\n"
        );

        let mut formula = Formula::new(Logic::Sat);
        formula.add_variables(1, 1, Block::Outer).unwrap();
        assert_eq!(formula.to_string(), "p cnf 1 0\n");
    }

    #[test]
    fn number_of_variables() {
        let mut formula = Formula::new(Logic::Sat);
        let max = i32::MAX.unsigned_abs() as usize;
        formula.add_variables(1, max - 1, Block::Outer).unwrap();
        assert!(formula.add_variables(2, 1, Block::Outer).is_err());
        assert!(formula.add_variables(usize::MAX, 2, Block::Outer).is_err());
    }

    #[test]
    fn models() {
        let literal = |number| Literal::new(number).unwrap();
        let model: Model = [2, -3, 5, -5].map(literal).into_iter().collect();

        for number in [2, -1, -3, -5, -100] {
            assert!(model.is_true(literal(number)));
            assert!(!model.is_true(-literal(number)));
        }
    }
}
