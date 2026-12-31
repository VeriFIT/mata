//! Binary decision diagrams, canonical representations of Boolean functions.
//!
//! The diagrams are reduced and ordered by the creation order of the variables, and their edges can complement. Two
//! [`Bdd`]s of one [`BddManager`] are therefore equal exactly when they stand for the same function.
//!
//! ```
//! use mata_core::bdd::{Bdd, BddError, BddManager};
//!
//! let mut bdds = BddManager::new();
//! let x = bdds.new_var()?;
//! let y = bdds.new_var()?;
//! let both = bdds.and(x, y)?;
//!
//! assert_eq!(bdds.or(!x, !y)?, !both);
//! assert_eq!(bdds.and(x, !x)?, Bdd::ZERO);
//! assert!(bdds.is_subset(both, x));
//! # Ok::<(), BddError>(())
//! ```
//!
//! An automaton can have such functions on its transitions. The module [`mintermization`](crate::mintermization) makes
//! plain symbols from them.

use std::ops::Not;

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap};

/// How many results of an operation have room from the start, as moving them to a larger map takes long.
const MIN_RESULTS: usize = 1 << 14;
/// The most results of an operation that are kept. A comparison can need far more of them than the diagrams have nodes.
const MAX_RESULTS: usize = 1 << 22;

/// Error from diagrams that become too large.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BddError {
    /// The diagrams of a manager need more nodes than it may have.
    #[error("the Boolean functions need more than {max_nodes} BDD nodes")]
    TooManyNodes {
        /// The largest number of nodes, from [`with_max_nodes`](BddManager::with_max_nodes).
        max_nodes: usize,
    },
    /// The functions of a [`MintermPartition`](crate::mintermization::MintermPartition) have more minterms in total
    /// than their manager may have nodes.
    #[error("the Boolean functions have more than {max_minterms} minterms in total")]
    TooManyMinterms {
        /// The largest number of minterms in total, from [`with_max_nodes`](BddManager::with_max_nodes).
        max_minterms: usize,
    },
}

/// A Boolean function, a handle to a node of a [`BddManager`].
///
/// The constants belong to every manager. Any other function has a meaning only for the manager that made it, and the
/// methods of another one panic or answer for some function of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Bdd(
    /// The index of the node shifted left by one, with the lowest bit set for its complement.
    u32,
);

impl Bdd {
    /// The function that is always true.
    pub const ONE: Bdd = Bdd(0);

    /// The function that is always false.
    pub const ZERO: Bdd = Bdd(1);

    /// Whether the function is always true.
    #[must_use]
    pub const fn is_one(self) -> bool {
        self.0 == Bdd::ONE.0
    }

    /// Whether the function is always false.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == Bdd::ZERO.0
    }

    const fn index(self) -> usize {
        (self.0 >> 1) as usize
    }

    const fn is_complement(self) -> bool {
        self.0 & 1 == 1
    }

    /// The complement of `self` if `is_complement`, otherwise `self`.
    const fn complement_if(self, is_complement: bool) -> Bdd {
        Bdd(self.0 ^ is_complement as u32)
    }
}

impl Not for Bdd {
    type Output = Bdd;

    fn not(self) -> Bdd {
        self.complement_if(true)
    }
}

/// The two operands of an operation that does not depend on their order, the one with the lower number first. So a
/// constant comes before any other function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Operands(Bdd, Bdd);

impl Operands {
    fn new(lhs: Bdd, rhs: Bdd) -> Operands {
        Operands(lhs.min(rhs), lhs.max(rhs))
    }
}

/// A step of an operation on two functions.
#[derive(Clone, Copy, Debug)]
enum Step {
    Visit(Operands),
    /// Joins the results for the functions where the variable is false and where it is true.
    Join {
        variable: u32,
        operands: Operands,
    },
}

/// A decision on a variable. The edge `high` is never a complement, which makes the diagrams canonical.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Node {
    variable: u32,
    /// The function where the variable is false.
    low: Bdd,
    /// The function where the variable is true.
    high: Bdd,
}

impl Node {
    /// The node of the constants, ordered after every variable.
    const TERMINAL: Node = Node {
        variable: u32::MAX,
        low: Bdd::ONE,
        high: Bdd::ONE,
    };
}

/// The results of an operation by its two operands.
type Results<T> = FxHashMap<Operands, T>;

/// The nodes of [`Bdd`]s. They are kept until the manager is dropped.
#[derive(Clone, Debug)]
pub struct BddManager {
    /// The nodes by their index. The first one is the terminal.
    nodes: IndexSet<Node, FxBuildHasher>,
    conjunctions: Results<Bdd>,
    disjointness: Results<bool>,
    /// A buffer for the steps of an operation that are left.
    steps: Vec<Step>,
    /// A buffer for the conjunctions that are parts of another one.
    parts: Vec<Bdd>,
    num_variables: u32,
    /// At most [`NUMBERED_NODES`](BddManager::NUMBERED_NODES).
    max_nodes: usize,
}

impl Default for BddManager {
    fn default() -> BddManager {
        BddManager {
            nodes: IndexSet::from_iter([Node::TERMINAL]),
            conjunctions: Results::with_capacity_and_hasher(MIN_RESULTS, FxBuildHasher),
            disjointness: Results::with_capacity_and_hasher(MIN_RESULTS, FxBuildHasher),
            steps: Vec::new(),
            parts: Vec::new(),
            num_variables: 0,
            max_nodes: BddManager::DEFAULT_MAX_NODES,
        }
    }
}

impl BddManager {
    /// The largest number of nodes unless [`with_max_nodes`](BddManager::with_max_nodes) sets another one, as a short
    /// formula can need a diagram that fills the memory.
    pub const DEFAULT_MAX_NODES: usize = 1 << 24;

    /// The number of nodes whose shifted index fits a [`Bdd`].
    const NUMBERED_NODES: usize = 1 << 31;

    /// A manager without variables and with at most [`DEFAULT_MAX_NODES`](BddManager::DEFAULT_MAX_NODES) nodes.
    #[must_use]
    pub fn new() -> BddManager {
        BddManager::default()
    }

    /// Sets the largest number of nodes of all diagrams together, where the node of the constants counts, too. No more
    /// than 2^31 are possible.
    ///
    /// ```
    /// use mata_core::bdd::{BddError, BddManager};
    ///
    /// let mut bdds = BddManager::new().with_max_nodes(3);
    /// let x = bdds.new_var()?;
    /// let y = bdds.new_var()?;
    /// assert_eq!(bdds.and(x, y), Err(BddError::TooManyNodes { max_nodes: 3 }));
    /// # Ok::<(), BddError>(())
    /// ```
    #[must_use]
    pub fn with_max_nodes(mut self, max_nodes: usize) -> BddManager {
        self.max_nodes = max_nodes.min(BddManager::NUMBERED_NODES);
        self
    }

    /// The largest number of nodes of all diagrams together.
    #[must_use]
    pub const fn max_nodes(&self) -> usize {
        self.max_nodes
    }

    /// The function that is true where a new variable is, ordered after the variables made before.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) if its node would be one too many.
    pub fn new_var(&mut self) -> Result<Bdd, BddError> {
        // Every variable has a node, so there are fewer variables than the number of the terminal.
        let bdd = self.node(self.num_variables, Bdd::ZERO, Bdd::ONE)?;
        self.num_variables += 1;

        Ok(bdd)
    }

    /// The conjunction of `lhs` and `rhs`.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) if a new node would be one too many.
    pub fn and(&mut self, lhs: Bdd, rhs: Bdd) -> Result<Bdd, BddError> {
        let operands = Operands::new(lhs, rhs);

        match self.known_conjunction(operands) {
            Some(conjunction) => Ok(conjunction),
            None => self.conjunction(operands),
        }
    }

    /// The disjunction of `lhs` and `rhs`.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) if a new node would be one too many.
    pub fn or(&mut self, lhs: Bdd, rhs: Bdd) -> Result<Bdd, BddError> {
        self.and(!lhs, !rhs).map(Bdd::not)
    }

    /// Whether `lhs` implies `rhs`, so that `rhs` is true wherever `lhs` is. No diagram is made for the answer.
    pub fn is_subset(&mut self, lhs: Bdd, rhs: Bdd) -> bool {
        self.is_disjoint(lhs, !rhs)
    }

    /// Whether `lhs` and `rhs` are never true together.
    #[inline]
    pub fn is_disjoint(&mut self, lhs: Bdd, rhs: Bdd) -> bool {
        let operands = Operands::new(lhs, rhs);

        self.known_disjointness(operands)
            .unwrap_or_else(|| self.are_disjoint(operands))
    }

    /// The value of `bdd` where the variables, in their creation order, have the values `assignment`. The variables
    /// without a value are false.
    #[must_use]
    pub fn is_satisfied(&self, mut bdd: Bdd, assignment: &[bool]) -> bool {
        while bdd.index() != 0 {
            let node = self.nodes[bdd.index()];
            let value = assignment.get(node.variable as usize);

            let edge = if value == Some(&true) {
                node.high
            } else {
                node.low
            };

            bdd = edge.complement_if(bdd.is_complement());
        }

        bdd.is_one()
    }

    /// The number of nodes of the diagram of `bdd`, with the node of the constants.
    #[must_use]
    pub fn num_nodes(&self, bdd: Bdd) -> usize {
        let mut visited = IndexSet::<usize, FxBuildHasher>::from_iter([bdd.index()]);
        let mut num_done = 0;

        while let Some(&index) = visited.get_index(num_done) {
            let node = self.nodes[index];
            visited.extend([node.low.index(), node.high.index()]);
            num_done += 1;
        }

        visited.len()
    }

    /// The conjunction of `operands` if it is simple or kept.
    fn known_conjunction(&self, operands: Operands) -> Option<Bdd> {
        match operands {
            Operands(Bdd::ONE, other) => Some(other),
            Operands(Bdd::ZERO, _) => Some(Bdd::ZERO),
            Operands(lhs, rhs) if lhs == rhs => Some(lhs),
            Operands(lhs, rhs) if lhs == !rhs => Some(Bdd::ZERO),
            _ => self.conjunctions.get(&operands).copied(),
        }
    }

    /// Computes the conjunction of `operands`. A recursion would be as deep as there are variables.
    fn conjunction(&mut self, operands: Operands) -> Result<Bdd, BddError> {
        self.steps.clear();
        self.parts.clear();
        self.steps.push(Step::Visit(operands));

        while let Some(step) = self.steps.pop() {
            match step {
                Step::Visit(operands) => match self.known_conjunction(operands) {
                    Some(conjunction) => self.parts.push(conjunction),
                    None => self.visit_parts(operands),
                },
                Step::Join { variable, operands } => {
                    let high = self.last_part();
                    let low = self.last_part();
                    let conjunction = self.node(variable, low, high)?;

                    keep(&mut self.conjunctions, operands, conjunction);
                    self.parts.push(conjunction);
                }
            }
        }

        Ok(self.last_part())
    }

    /// Takes the last conjunction that is not a part of another one yet.
    fn last_part(&mut self) -> Bdd {
        self.parts
            .pop()
            .expect("the parts are conjoined before the whole")
    }

    /// Whether `operands` are never true together, if this is simple or kept.
    #[inline]
    fn known_disjointness(&self, operands: Operands) -> Option<bool> {
        match operands {
            Operands(Bdd::ONE, other) => Some(other.is_zero()),
            Operands(Bdd::ZERO, _) => Some(true),
            Operands(lhs, rhs) if lhs == rhs => Some(false),
            Operands(lhs, rhs) if lhs == !rhs => Some(true),
            _ => self.disjointness.get(&operands).copied(),
        }
    }

    /// Finds out whether `operands` are never true together.
    fn are_disjoint(&mut self, operands: Operands) -> bool {
        self.steps.clear();
        self.steps.push(Step::Visit(operands));

        while let Some(step) = self.steps.pop() {
            match step {
                Step::Visit(operands) => match self.known_disjointness(operands) {
                    Some(true) => {}
                    Some(false) => {
                        // The functions that wait for the answers for their parts are not disjoint either.
                        for step in self.steps.drain(..) {
                            if let Step::Join { operands, .. } = step {
                                keep(&mut self.disjointness, operands, false);
                            }
                        }

                        return false;
                    }
                    None => self.visit_parts(operands),
                },
                Step::Join { operands, .. } => keep(&mut self.disjointness, operands, true),
            }
        }

        true
    }

    /// Lets the next steps visit `operands` where their first variable is false, then where it is true, and join both.
    fn visit_parts(&mut self, operands: Operands) {
        let (variable, low, high) = self.cofactors(operands);

        self.steps.extend([
            Step::Join { variable, operands },
            Step::Visit(high),
            Step::Visit(low),
        ]);
    }

    /// The function that is `low` where the variable is false and `high` where it is true.
    fn node(&mut self, variable: u32, low: Bdd, high: Bdd) -> Result<Bdd, BddError> {
        if low == high {
            return Ok(low);
        }

        let is_complement = high.is_complement();
        let node = Node {
            variable,
            low: low.complement_if(is_complement),
            high: high.complement_if(is_complement),
        };

        let (index, is_new) = self.nodes.insert_full(node);

        if is_new && index >= self.max_nodes {
            self.nodes.pop();
            return Err(BddError::TooManyNodes {
                max_nodes: self.max_nodes,
            });
        }

        let index = u32::try_from(index).expect("there are at most 2^31 nodes");

        Ok(Bdd(index << 1).complement_if(is_complement))
    }

    /// The first variable of the two functions, and the functions where it is false and where it is true.
    #[inline]
    fn cofactors(&self, operands: Operands) -> (u32, Operands, Operands) {
        let Operands(lhs, rhs) = operands;
        let lhs_node = self.nodes[lhs.index()];
        let rhs_node = self.nodes[rhs.index()];
        let variable = lhs_node.variable.min(rhs_node.variable);

        let split = |bdd: Bdd, node: Node| {
            if node.variable == variable {
                let is_complement = bdd.is_complement();
                (
                    node.low.complement_if(is_complement),
                    node.high.complement_if(is_complement),
                )
            } else {
                (bdd, bdd)
            }
        };

        let (lhs_low, lhs_high) = split(lhs, lhs_node);
        let (rhs_low, rhs_high) = split(rhs, rhs_node);

        (
            variable,
            Operands::new(lhs_low, rhs_low),
            Operands::new(lhs_high, rhs_high),
        )
    }
}

/// Adds a result after forgetting all others if they are too many.
fn keep<T>(results: &mut Results<T>, operands: Operands, result: T) {
    if results.len() == MAX_RESULTS {
        results.clear();
    }

    results.insert(operands, result);
}
