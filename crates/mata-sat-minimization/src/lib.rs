//! Automata with the fewest states, found by a SAT or QBF solver.
//!
//! [`minimize`] makes the smallest automaton for the language of a given one. It takes the solver as a function.
//!
//! ```
//! use mata_core::Nfa;
//! use mata_sat_minimization::{Formula, Goal, Literal, Model, minimize};
//!
//! /// Tries all values of the variables, which is enough for the small formulas here.
//! fn solve(formula: &Formula) -> Option<Model> {
//!     (0..1_u64 << formula.num_variables()).find_map(|values| {
//!         let is_true = |literal: &Literal| {
//!             (values >> (literal.variable() - 1) & 1 == 1) == literal.is_positive()
//!         };
//!         let mut clauses = formula.clauses();
//!
//!         clauses.all(|clause| clause.iter().any(is_true)).then(|| {
//!             let variables = (1..).map_while(Literal::new).take(formula.num_variables());
//!             variables.filter(is_true).collect()
//!         })
//!     })
//! }
//!
//! // The words a and b, with four states where two are enough.
//! let nfa = Nfa::from_word(b"a") | &Nfa::from_word(b"b");
//! assert_eq!(nfa.num_states(), 4);
//!
//! let smallest = minimize(&nfa, Goal::NfaBySat, |formula| Ok(solve(formula)))?;
//! assert_eq!(smallest.num_states(), 2);
//! assert!(smallest.is_equivalent_to(&nfa));
//! # Ok::<(), mata_sat_minimization::MinimizationError>(())
//! ```
//!
//! On Unix, `ExternalSolver` runs an installed solver. It has no limit on the time unless the caller gives one.
//!
//! The solver looks for an automaton with one state, two states and so on that accepts and rejects the right ones of a
//! few sample words. If it finds one with another language, a word that tells them apart becomes a sample, and the
//! solver is asked again. If there is none, no automaton with so few states has the language. [`find_smaller`] is this
//! search for callers who compare the languages themselves.
//!
//! The automata are those of the crate [`mata_core`].
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

mod encoding;
mod formula;
#[cfg(all(unix, not(target_os = "emscripten")))]
mod solver;

use std::collections::{BTreeMap, BTreeSet};

use mata_core::nfa::{Direction, Distinction};
use mata_core::{Nfa, Symbol, Word};
use thiserror::Error;

use encoding::encode;

pub use formula::{Formula, Literal, Logic, Model};
#[cfg(all(unix, not(target_os = "emscripten")))]
pub use solver::{ExternalSolver, Origin, Problem, SolverError};

#[cfg(all(doctest, unix, not(target_os = "emscripten")))]
#[doc = include_str!("../README.md")]
struct Readme;

/// What to look for, and with what.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Goal {
    /// A nondeterministic automaton, with a SAT solver.
    NfaBySat,
    /// A deterministic automaton, with a SAT solver.
    DfaBySat,
    /// A nondeterministic automaton, with a QBF solver. Its formulas are smaller, but harder.
    NfaByQbf,
}

impl Goal {
    /// What the solver has to be able to decide.
    #[must_use]
    pub fn logic(self) -> Logic {
        match self {
            Goal::NfaBySat | Goal::DfaBySat => Logic::Sat,
            Goal::NfaByQbf => Logic::Qbf,
        }
    }
}

/// Words that an automaton has to accept or to reject.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Samples {
    /// The words to accept.
    pub accepted: BTreeSet<Word>,
    /// The words to reject.
    pub rejected: BTreeSet<Word>,
}

/// How the language of an automaton differs from the wanted one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// It is the wanted one.
    Equal,
    /// The word is missing.
    Missing(Word),
    /// The word is not wanted.
    Extra(Word),
}

/// A search that came to no result.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum MinimizationError {
    /// The formula needs more variables than the solvers can number.
    #[error("the formula for the solver has too many variables")]
    TooManyVariables,
    /// A sample word has a symbol that is not one of the automaton.
    #[error("a sample word has the unknown symbol {symbol}")]
    UnknownSymbol {
        /// The first such symbol.
        symbol: Symbol,
    },
    /// A verdict that an earlier one contradicts, or a wrong model.
    #[error(
        "The automaton found by the solver does not agree with the sample words it was built from."
    )]
    WrongModel,
    /// The solver failed.
    #[cfg(all(unix, not(target_os = "emscripten")))]
    #[error(transparent)]
    Solver(#[from] SolverError),
    /// This platform cannot run a solver.
    #[cfg(not(all(unix, not(target_os = "emscripten"))))]
    #[doc(hidden)]
    #[error("Running an external {0} solver is not supported on this platform.")]
    NoSolver(Logic),
}

/// An automaton of the same language as `nfa` with the fewest states that there are.
///
/// For [`DfaBySat`](Goal::DfaBySat), it is the smallest deterministic one, where transitions can be missing.
/// Transitions under [`EPSILON`](Symbol::EPSILON) read nothing, and the result has none of them. If they are letters of
/// your automaton, [`map_symbols`](Nfa::map_symbols) can give them another symbol before.
///
/// `solve` gives a model of a formula, or `None` if there is none. It is not called if a single state is enough and the
/// faster reductions find this out.
///
/// The formulas grow with the number of symbols times the square of the number of states, so this is for small
/// automata.
///
/// # Errors
///
/// - An error of `solve`.
/// - [`TooManyVariables`](MinimizationError::TooManyVariables).
/// - [`WrongModel`](MinimizationError::WrongModel) if the automaton from a model does not agree with the samples.
pub fn minimize(
    nfa: &Nfa,
    goal: Goal,
    solve: impl FnMut(&Formula) -> Result<Option<Model>, MinimizationError>,
) -> Result<Nfa, MinimizationError> {
    let is_deterministic = goal == Goal::DfaBySat;
    let mut nfa = nfa.clone();
    nfa.remove_epsilon(Symbol::EPSILON);
    nfa.trim();

    if nfa.num_states() == 0 {
        let mut empty = Nfa::new();

        if is_deterministic {
            // A deterministic automaton has an initial state.
            empty.initial.insert(0);
        }

        return Ok(empty);
    }

    let symbols = nfa.used_symbols();
    let numbers = (0..).map(Symbol::new);
    let number_of: BTreeMap<Symbol, Symbol> = symbols.iter().copied().zip(numbers).collect();
    let wanted = nfa.map_symbols(|symbol| number_of[&symbol]);

    let mut result = if is_deterministic {
        wanted.determinize()
    } else {
        wanted.reduce_by_simulation(Direction::Forward).0
    };

    result.trim();

    if result.num_states() > 1 {
        // The empty word needs no comparison.
        let mut samples = Samples::default();

        let words = if wanted.accepts(Word::new()) {
            &mut samples.accepted
        } else {
            &mut samples.rejected
        };

        words.insert(Word::new());

        let judge = |found: &Nfa| match wanted.find_distinguishing_word(found) {
            None => Verdict::Equal,
            Some(Distinction::OnlyFirst(word)) => Verdict::Missing(word),
            Some(Distinction::OnlySecond(word)) => Verdict::Extra(word),
        };

        let num_states = result.num_states();
        let smaller = find_smaller(goal, num_states, symbols.len(), samples, solve, judge)?;
        result = smaller.unwrap_or(result);
    }

    Ok(result.map_symbols(|number| symbols[number.value() as usize]))
}

/// Looks for an automaton with fewer than `num_states` states and as few as possible.
///
/// [`minimize`] does this for the language of an automaton. This function is for a language that is known in another
/// way, or for a comparison of your own.
///
/// The result is `None` if there is no such automaton. No transition, initial or final state of a nondeterministic
/// result can be removed without a change of the language.
///
/// - The automaton reads only the symbols from 0 to `num_symbols - 1`.
/// - `samples` are words that are known in advance. There may be none.
/// - `solve` gives a model of a formula, or `None` if there is none.
/// - `judge` compares the language of an automaton with the wanted one, which must not be empty.
///
/// ```
/// use mata_core::Symbol;
/// use mata_sat_minimization::{Goal, Samples, Verdict, find_smaller};
/// # use mata_sat_minimization::{Formula, Literal, Model};
/// #
/// # fn solve(formula: &Formula) -> Option<Model> {
/// #     (0..1_u64 << formula.num_variables()).find_map(|values| {
/// #         let is_true = |literal: &Literal| {
/// #             (values >> (literal.variable() - 1) & 1 == 1) == literal.is_positive()
/// #         };
/// #         let mut clauses = formula.clauses();
/// #
/// #         clauses.all(|clause| clause.iter().any(is_true)).then(|| {
/// #             let variables = (1..).map_while(Literal::new).take(formula.num_variables());
/// #             variables.filter(is_true).collect()
/// #         })
/// #     })
/// # }
///
/// // The words of an even length over one symbol.
/// let is_wanted = |word: &[Symbol]| word.len() % 2 == 0;
///
/// // The function `solve` is that of the front page of this crate.
/// let smallest = find_smaller(
///     Goal::NfaBySat,
///     3,
///     1,
///     Samples::default(),
///     |formula| Ok(solve(formula)),
///     |candidate| {
///         // An automaton with one or two states that is right on these words is right on all.
///         let mut words = (0..8).map(|len| vec![Symbol::new(0); len]);
///
///         match words.find(|word| candidate.accepts(word) != is_wanted(word)) {
///             None => Verdict::Equal,
///             Some(word) if is_wanted(&word) => Verdict::Missing(word),
///             Some(word) => Verdict::Extra(word),
///         }
///     },
/// )?;
///
/// assert_eq!(smallest.map(|nfa| nfa.num_states()), Some(2));
/// # Ok::<(), mata_sat_minimization::MinimizationError>(())
/// ```
///
/// The formulas grow with the number of symbols times the square of the number of states, and with the length of the
/// samples.
///
/// # Errors
///
/// - An error of `solve`.
/// - [`TooManyVariables`](MinimizationError::TooManyVariables).
/// - [`UnknownSymbol`](MinimizationError::UnknownSymbol) if a sample or a word of `judge` has a symbol that is not
///   below `num_symbols`.
/// - [`WrongModel`](MinimizationError::WrongModel) if `judge` returns one of the samples.
pub fn find_smaller(
    goal: Goal,
    num_states: usize,
    num_symbols: usize,
    mut samples: Samples,
    mut solve: impl FnMut(&Formula) -> Result<Option<Model>, MinimizationError>,
    mut judge: impl FnMut(&Nfa) -> Verdict,
) -> Result<Option<Nfa>, MinimizationError> {
    for word in samples.accepted.iter().chain(&samples.rejected) {
        check_symbols(word, num_symbols)?;
    }

    for num_states in 1..num_states {
        loop {
            let (formula, automaton) = encode(goal, num_states, num_symbols, &samples)?;

            let Some(model) = solve(&formula)? else {
                break;
            };

            let mut candidate = automaton.decode(&model);

            let (word, words) = match judge(&candidate) {
                Verdict::Equal => {
                    if goal != Goal::DfaBySat {
                        remove_unneeded(&mut candidate, judge);
                    }

                    return Ok(Some(candidate));
                }
                Verdict::Missing(word) => (word, &mut samples.accepted),
                Verdict::Extra(word) => (word, &mut samples.rejected),
            };

            check_symbols(&word, num_symbols)?;

            if !words.insert(word) {
                return Err(MinimizationError::WrongModel);
            }
        }
    }

    Ok(None)
}

/// Checks that all symbols of `word` are below `num_symbols`.
fn check_symbols(word: &[Symbol], num_symbols: usize) -> Result<(), MinimizationError> {
    let is_unknown = |symbol: &Symbol| symbol.value() as usize >= num_symbols;

    match word.iter().copied().find(is_unknown) {
        Some(symbol) => Err(MinimizationError::UnknownSymbol { symbol }),
        None => Ok(()),
    }
}

/// Removes the transitions, initial and final states without which the language stays the same.
fn remove_unneeded(nfa: &mut Nfa, mut judge: impl FnMut(&Nfa) -> Verdict) {
    let mut remove_if_unneeded = |nfa: &mut Nfa, remove: &dyn Fn(&mut Nfa) -> bool| {
        let mut smaller = nfa.clone();
        remove(&mut smaller);

        if judge(&smaller) == Verdict::Equal {
            *nfa = smaller;
        }
    };

    for transition in nfa.delta.transitions().collect::<Vec<_>>() {
        remove_if_unneeded(nfa, &|nfa| {
            nfa.delta
                .remove(transition.source, transition.symbol, transition.target)
        });
    }

    for state in &nfa.initial.clone() {
        remove_if_unneeded(nfa, &|nfa| nfa.initial.remove(*state));
    }

    for state in &nfa.finals.clone() {
        remove_if_unneeded(nfa, &|nfa| nfa.finals.remove(*state));
    }
}
