//! Minterms of Boolean functions, which make symbols for transitions that have formulas over bits.
//!
//! An automaton can read vectors of bits, with a Boolean formula over the bits on every transition. Mintermization
//! splits all vectors into minterms, the largest sets of vectors that no formula tells apart, and makes every minterm
//! one symbol. A transition then becomes one transition for each minterm that satisfies its formula.
//!
//! # Your own formulas
//!
//! No text is needed. A [`BddManager`] makes the functions of the formulas, and a [`MintermPartition`] has their
//! minterms.
//!
//! ```
//! use mata_core::bdd::{BddError, BddManager};
//! use mata_core::mintermization::MintermPartition;
//! use mata_core::{Nfa, State, Symbol};
//!
//! // Every step of a run has two bits. A request needs a grant in the next step.
//! let mut bdds = BddManager::new();
//! let request = bdds.new_var()?;
//! let grant = bdds.new_var()?;
//! let [idle, waiting] = [0, 1].map(State::from);
//! let transitions = [(idle, !request, idle), (idle, request, waiting), (waiting, grant, idle)];
//!
//! // There are four minterms, as the formulas tell all values of the two bits apart.
//! let functions = transitions.map(|(_, function, _)| function);
//! let partition = MintermPartition::new(&mut bdds, &functions)?;
//! let symbols: Vec<_> = (0..).map(Symbol::new).take(partition.minterms.len()).collect();
//! assert_eq!(symbols.len(), 4);
//!
//! let mut nfa = Nfa::new();
//! nfa.initial.insert(idle);
//! nfa.finals.insert(idle);
//!
//! for ((source, _, target), minterms) in transitions.into_iter().zip(&partition.minterms_of_source) {
//!     for &minterm in minterms {
//!         nfa.delta.insert(source, symbols[minterm], target);
//!     }
//! }
//!
//! // A step is the minterm that its bits satisfy.
//! let step = |values: [bool; 2]| {
//!     let minterm = partition.minterm_of(&bdds, &values);
//!     symbols[minterm.expect("every step satisfies a minterm")]
//! };
//!
//! assert!(nfa.accepts([step([true, false]), step([false, true])]));
//! assert!(!nfa.accepts([step([true, false]), step([false, false])]));
//! # Ok::<(), BddError>(())
//! ```
//!
//! Automata that are compared or combined need one partition for the formulas of all of them, so that a symbol stands
//! for the same vectors everywhere. The symbols of all minterms are the alphabet that operations such as
//! [`complement`](crate::Automaton::complement) take.
//!
//! # Automata in a text
//!
//! - [`Nfa::parse`](crate::Nfa::parse) reads one automaton of the type `NFA-bits` in the
//!   [`.mata` format](crate::parser).
//! - A [`BitvectorReader`](crate::nfa::BitvectorReader) reads several automata, which share their minterms.
//! - A [`Mintermization`] takes [`IntermediateAutomaton`]s, which have names and formulas, and returns them with the
//!   numbers of the minterms as symbols.
//!
//! # Intervals of symbols
//!
//! Transitions can also have intervals of numbers in place of formulas. The operations of an
//! [`IntervalNfa`](crate::IntervalNfa) work on them as they are. For algorithms that need plain symbols, an
//! [`AlphabetPartition`](crate::nfa::AlphabetPartition) has the classes of symbols that the intervals do not tell
//! apart, and an [`NftPartition`](crate::nft::NftPartition) has those of a transducer.

use std::borrow::Borrow;

use indexmap::{IndexMap, IndexSet};
use rustc_hash::FxBuildHasher;

use crate::bdd::{Bdd, BddError, BddManager};
use crate::parser::{
    AlphabetKind, AutomatonKind, Formula, FormulaRef, IntermediateAutomaton, Node, Operand,
    OperandKind, Operator, Transition,
};

/// Error from mintermizing an automaton.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MintermizationError {
    /// The automaton is not an NFA with vectors of bits as symbols.
    #[error("We currently support mintermization only for NFA with bitvectors")]
    Unsupported,
    /// A transition whose formula is not a conjunction of a formula over symbols and a target state.
    #[error("Malformed transition from '{state}': expected a symbol formula and a target state")]
    MalformedTransition {
        /// The source of the transition.
        state: String,
    },
    /// The formulas are too large.
    #[error(transparent)]
    Bdd(#[from] BddError),
}

/// A set of vectors that no function so far tells apart.
#[derive(Clone, Copy, Debug)]
struct Region {
    bdd: Bdd,
    /// The index of the link for the last function that the region implies.
    last_link: Option<usize>,
}

/// A function that a region implies, in a list shared by the regions that were split from one.
#[derive(Clone, Copy, Debug)]
struct Link {
    /// The index of the function.
    source: usize,
    previous: Option<usize>,
}

/// The minterms of a list of Boolean functions.
///
/// The page of the [module](self) makes an automaton from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MintermPartition {
    /// The minterms in the order in which the functions split them off.
    pub minterms: Vec<Bdd>,
    /// For each of the functions, the indices of the minterms that imply it, in ascending order.
    pub minterms_of_source: Vec<Vec<usize>>,
}

impl MintermPartition {
    /// The minterms of the functions `sources` of `bdds`, a single one if there are none.
    ///
    /// There can be one for every subset of the functions.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) or [`TooManyMinterms`](BddError::TooManyMinterms) if there are more
    /// nodes, or pairs of a function and a minterm that implies it, than [`max_nodes`](BddManager::max_nodes).
    pub fn new(bdds: &mut BddManager, sources: &[Bdd]) -> Result<MintermPartition, BddError> {
        let mut links = Vec::new();
        let mut regions = vec![Region {
            bdd: Bdd::ONE,
            last_link: None,
        }];

        for (source_index, &source) in sources.iter().enumerate() {
            let mut next = Vec::with_capacity(regions.len());

            for region in regions {
                // Most regions are not split, which is found out without making any function.
                if bdds.is_disjoint(region.bdd, source) {
                    next.push(region);
                    continue;
                }

                let is_inside = bdds.is_subset(region.bdd, source);

                let inside = if is_inside {
                    region.bdd
                } else {
                    bdds.and(region.bdd, source)?
                };

                if links.len() == bdds.max_nodes() {
                    return Err(BddError::TooManyMinterms {
                        max_minterms: links.len(),
                    });
                }

                links.push(Link {
                    source: source_index,
                    previous: region.last_link,
                });
                next.push(Region {
                    bdd: inside,
                    last_link: Some(links.len() - 1),
                });

                if !is_inside {
                    next.push(Region {
                        bdd: bdds.and(region.bdd, !source)?,
                        ..region
                    });
                }
            }

            regions = next;
        }

        let mut minterms_of_source = vec![Vec::new(); sources.len()];

        for (minterm, region) in regions.iter().enumerate() {
            let mut last_link = region.last_link;
            while let Some(link) = last_link.map(|index| links[index]) {
                minterms_of_source[link.source].push(minterm);
                last_link = link.previous;
            }
        }

        Ok(MintermPartition {
            minterms: regions.iter().map(|region| region.bdd).collect(),
            minterms_of_source,
        })
    }

    /// The index of the minterm that is true where the variables, in their creation order, have these `values`. The
    /// variables without a value are false.
    ///
    /// `bdds` is the manager that the partition was made with. There is always such a minterm, except in an empty
    /// partition from [`default`](MintermPartition::default).
    #[must_use]
    pub fn minterm_of(&self, bdds: &BddManager, values: &[bool]) -> Option<usize> {
        self.minterms
            .iter()
            .position(|&minterm| bdds.is_satisfied(minterm, values))
    }
}

/// The symbols known at a moment, from [`checkpoint`](Mintermization::checkpoint).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Checkpoint {
    /// The number of symbols.
    pub num_symbols: usize,
    /// The number of formulas whose functions are kept.
    pub num_formulas: usize,
}

/// A transition whose formula is a Boolean function, given by its index in a list.
#[derive(Clone, Copy, Debug)]
struct Labelled<'f, 'a> {
    source: &'f Operand<'a>,
    target: &'f Operand<'a>,
    bdd: usize,
}

impl<'a> Labelled<'_, 'a> {
    /// The transitions over the minterms in `partition` that imply the function.
    fn split(&self, partition: &MintermPartition) -> impl Iterator<Item = Transition<'a>> {
        partition.minterms_of_source[self.bdd]
            .iter()
            .map(|minterm| {
                let symbol = Operand::new(minterm.to_string(), OperandKind::Symbol);
                Transition {
                    source: self.source.clone(),
                    formula: Formula::conjunction(symbol, self.target.clone()),
                }
            })
    }
}

/// Mintermizes automata and keeps the variables that the symbols in their formulas stand for.
///
/// A name stands for the same variable in all automata mintermized by one value.
///
/// ```
/// use mata_core::mintermization::Mintermization;
/// use mata_core::parser::{IntermediateAutomaton, Quotes};
///
/// let text = "@NFA-bits\n%Initial q0\n%Final q1\nq0 a0 | a1 q1\nq0 !a1 q0\n";
/// let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop)?;
/// let mintermized = Mintermization::new().mintermize(&automata[0])?;
///
/// let transitions = mintermized
///     .transitions
///     .iter()
///     .map(|transition| transition.formula.to_string())
///     .collect::<Vec<_>>();
/// assert_eq!(transitions, ["0 & q1", "1 & q1", "0 & q0", "2 & q0"]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct Mintermization {
    bdds: BddManager,
    /// The variables by the names of the symbols, in their creation order.
    symbols: IndexMap<String, Bdd, FxBuildHasher>,
    /// The functions of formulas seen before by their keys, in the order in which they were seen. One formula usually
    /// labels many transitions.
    formulas: IndexMap<Vec<u8>, Bdd, FxBuildHasher>,
    /// A buffer for the key of a formula to look up.
    key: Vec<u8>,
}

impl Mintermization {
    /// Without any symbols.
    #[must_use]
    pub fn new() -> Mintermization {
        Mintermization::default()
    }

    /// Sets the largest number of nodes of the functions of formulas and minterms, which is
    /// [`DEFAULT_MAX_NODES`](BddManager::DEFAULT_MAX_NODES) otherwise.
    #[must_use]
    pub fn with_max_nodes(mut self, max_nodes: usize) -> Mintermization {
        self.bdds = self.bdds.with_max_nodes(max_nodes);
        self
    }

    /// The functions of the symbols and formulas, for further operations on them.
    ///
    /// No other manager may take its place, as the functions belong to this one.
    #[doc(hidden)]
    pub const fn bdds_mut(&mut self) -> &mut BddManager {
        &mut self.bdds
    }

    /// The variable of the symbol `name`, a new one if the name is new.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) if a new node would be one too many.
    pub fn symbol(&mut self, name: impl AsRef<str>) -> Result<Bdd, BddError> {
        let name = name.as_ref();

        if let Some(&bdd) = self.symbols.get(name) {
            return Ok(bdd);
        }

        let bdd = self.bdds.new_var()?;
        self.symbols.insert(name.to_owned(), bdd);

        Ok(bdd)
    }

    /// The Boolean function of `formula`. New names get variables from left to right.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) if a new node would be one too many.
    pub fn formula(&mut self, formula: FormulaRef<'_, '_>) -> Result<Bdd, BddError> {
        if let Some(operand) = formula.as_operand() {
            return self.operand(operand);
        }

        if let Some(bdd) = self.known_formula(formula) {
            return Ok(bdd);
        }

        let bdd = self.evaluate(formula)?;
        self.formulas.insert(self.key.clone(), bdd);

        Ok(bdd)
    }

    /// The function of `formula`. `None` if [`formula`](Self::formula) has not been called with it, or if it is a
    /// single operand.
    fn known_formula(&mut self, formula: FormulaRef<'_, '_>) -> Option<Bdd> {
        self.key.clear();
        append_key(&mut self.key, formula);

        self.formulas.get(&self.key).copied()
    }

    /// The symbols known so far.
    #[must_use]
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            num_symbols: self.symbols.len(),
            num_formulas: self.formulas.len(),
        }
    }

    /// Forgets the symbols that are newer than `checkpoint`. Their names get new variables later.
    pub fn rollback(&mut self, checkpoint: Checkpoint) {
        self.symbols.truncate(checkpoint.num_symbols);
        self.formulas.truncate(checkpoint.num_formulas);
    }

    /// The minterms of the functions `sources`, a single one if there are none.
    ///
    /// # Errors
    ///
    /// [`TooManyNodes`](BddError::TooManyNodes) or [`TooManyMinterms`](BddError::TooManyMinterms) as for
    /// [`MintermPartition`].
    pub fn partition(&mut self, sources: &[Bdd]) -> Result<MintermPartition, BddError> {
        MintermPartition::new(&mut self.bdds, sources)
    }

    /// Mintermizes `automaton`. The symbols of the result are the numbers of the minterms.
    ///
    /// # Errors
    ///
    /// A [`MintermizationError`] if `automaton` is not an NFA with vectors of bits as symbols, has a malformed
    /// transition or if the formulas are too large.
    pub fn mintermize<'a>(
        &mut self,
        automaton: &IntermediateAutomaton<'a>,
    ) -> Result<IntermediateAutomaton<'a>, MintermizationError> {
        self.mintermize_all(&[automaton])
            .map(|mut automata| automata.remove(0))
    }

    /// Mintermizes `automata` over minterms that they share, so that the same symbol of two results stands for the
    /// same vectors.
    ///
    /// The transitions come in the order of the original ones, and those that come from one transition in the order of
    /// their symbols. Transitions whose formulas cannot be satisfied are left out.
    ///
    /// # Errors
    ///
    /// A [`MintermizationError`] if an automaton is not an NFA with vectors of bits as symbols, has a malformed
    /// transition or if the formulas are too large.
    pub fn mintermize_all<'a>(
        &mut self,
        automata: &[impl Borrow<IntermediateAutomaton<'a>>],
    ) -> Result<Vec<IntermediateAutomaton<'a>>, MintermizationError> {
        let mut sources = IndexSet::<Bdd, FxBuildHasher>::default();
        let mut labelled = Vec::with_capacity(automata.len());

        for automaton in automata.iter().map(Borrow::borrow) {
            if automaton.kind != AutomatonKind::Nfa || automaton.alphabet != AlphabetKind::Bitvector
            {
                return Err(MintermizationError::Unsupported);
            }

            let mut transitions = Vec::with_capacity(automaton.transitions.len());

            for transition in &automaton.transitions {
                let Some((symbols, target)) = transition.symbols_and_target() else {
                    return Err(MintermizationError::MalformedTransition {
                        state: transition.source.token().to_owned(),
                    });
                };

                let bdd = self.formula(symbols)?;
                transitions.push(Labelled {
                    source: &transition.source,
                    target,
                    bdd: sources.insert_full(bdd).0,
                });
            }

            labelled.push(transitions);
        }

        let sources = sources.into_iter().collect::<Vec<_>>();
        let partition = self.partition(&sources)?;
        let mintermized = automata
            .iter()
            .map(Borrow::borrow)
            .zip(labelled)
            .map(|(automaton, transitions)| IntermediateAutomaton {
                kind: automaton.kind,
                alphabet: AlphabetKind::Explicit,
                namings: automaton.namings.clone(),
                initial_formula: automaton.initial_formula.clone(),
                final_formula: automaton.final_formula.clone(),
                transitions: transitions
                    .iter()
                    .flat_map(|transition| transition.split(&partition))
                    .collect(),
            })
            .collect();

        Ok(mintermized)
    }

    /// The function of `operand`.
    fn operand(&mut self, operand: &Operand<'_>) -> Result<Bdd, BddError> {
        match operand.kind() {
            OperandKind::True => Ok(Bdd::ONE),
            OperandKind::False => Ok(Bdd::ZERO),
            _ => self.symbol(operand.name()),
        }
    }

    /// The function of `formula`, evaluated from the operands up.
    fn evaluate(&mut self, formula: FormulaRef<'_, '_>) -> Result<Bdd, BddError> {
        let mut operands = Vec::new();
        let pop =
            |operands: &mut Vec<Bdd>| operands.pop().expect("every operator follows its operands");

        for node in formula.postfix() {
            let bdd = match node {
                Node::Operand(operand) => self.operand(operand)?,
                Node::Operator(Operator::Not) => !pop(&mut operands),
                Node::Operator(operator) => {
                    let rhs = pop(&mut operands);
                    let lhs = pop(&mut operands);

                    if *operator == Operator::And {
                        self.bdds.and(lhs, rhs)?
                    } else {
                        self.bdds.or(lhs, rhs)?
                    }
                }
            };

            operands.push(bdd);
        }

        Ok(pop(&mut operands))
    }
}

/// Appends the nodes of `formula` in postfix order to `key`. Formulas with different functions have different keys.
fn append_key(key: &mut Vec<u8>, formula: FormulaRef<'_, '_>) {
    /// The byte before each node. No name has it, as it is not a part of any character in UTF-8.
    const START: u8 = 0xFF;

    for node in formula.postfix() {
        match node {
            Node::Operator(Operator::Not) => key.extend([START, b'!']),
            Node::Operator(Operator::And) => key.extend([START, b'&']),
            Node::Operator(Operator::Or) => key.extend([START, b'|']),
            Node::Operand(operand) => {
                // A constant and a symbol can have the same name.
                let kind = match operand.kind() {
                    OperandKind::True | OperandKind::False => b'c',
                    _ => b's',
                };

                key.extend([START, kind]);
                key.extend_from_slice(operand.name().as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Quotes;

    #[test]
    fn known_formulas() -> Result<(), BddError> {
        let mut mintermization = Mintermization::new();
        let text = "@NFA-bits\nq0 (a1 | !a2) & q1\nq0 (a1 | a2) & q1\nq0 a1 q1\n";
        let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop).unwrap();
        let [formula, other, operand] = [0, 1, 2].map(|index| {
            let transition = &automata[0].transitions[index];
            transition.symbols_and_target().unwrap().0
        });

        let checkpoint = mintermization.checkpoint();
        assert_eq!(mintermization.known_formula(formula), None);

        let function = mintermization.formula(formula)?;
        mintermization.formula(operand)?;
        assert_eq!(mintermization.known_formula(formula), Some(function));
        assert_eq!(mintermization.known_formula(other), None);
        assert_eq!(mintermization.known_formula(operand), None);

        mintermization.rollback(checkpoint);
        assert_eq!(mintermization.known_formula(formula), None);

        Ok(())
    }
}
