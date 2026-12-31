//! Formulas that describe the automata with a given number of states that agree with sample words.
//!
//! There is a variable for each transition, initial and final state that the automaton can have. Their values in a
//! model are the automaton. More variables make it agree with the samples.
//!
//! - For a word to accept, they choose the states of one accepting run.
//! - For the words to reject, SAT needs the states that are reachable after each of their prefixes. None of them may be
//!   final after a whole word. Words share the variables of a common prefix.
//! - In QBF, universal variables choose any run on a word to reject by the binary codes of its states, and the formula
//!   says that this run is not accepting. This takes fewer variables, but such formulas are harder.
//! - A deterministic automaton has one state after each prefix of all samples. This is the encoding of Heule and
//!   Verwer.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Neg as _;

use mata_core::{Nfa, State, Symbol, Word};

use crate::formula::{Block, Formula, Literal, Model, Table};
use crate::{Goal, MinimizationError, Samples};

/// The variables of an automaton whose symbols are numbered from 0 on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AutomatonVariables {
    num_states: usize,
    num_symbols: usize,
    /// A row for each state and each symbol under it, with a column for each target.
    transitions: Table,
    /// One row. A deterministic automaton has none, its initial state is state 0.
    initial: Option<Table>,
    /// One row.
    finals: Table,
}

impl AutomatonVariables {
    fn transition(&self, source: usize, symbol: Symbol, target: usize) -> Literal {
        let symbol = symbol.value() as usize;

        self.transitions
            .get(source * self.num_symbols + symbol, target)
    }

    fn is_final(&self, state: usize) -> Literal {
        self.finals.get(0, state)
    }

    /// The automaton that `model` describes.
    pub(crate) fn decode(&self, model: &Model) -> Nfa {
        let mut nfa = Nfa::with_states(self.num_states);
        let states_in = |table: Table| {
            State::first(self.num_states)
                .filter(move |state| model.is_true(table.get(0, state.index())))
        };

        match self.initial {
            Some(initial) => nfa.initial.extend(states_in(initial)),
            None => nfa.initial.extend([State::from(0)]),
        }

        nfa.finals.extend(states_in(self.finals));

        for source in 0..self.num_states {
            for symbol in (0..).map(Symbol::new).take(self.num_symbols) {
                for target in 0..self.num_states {
                    if model.is_true(self.transition(source, symbol, target)) {
                        nfa.delta.insert(
                            State::from_index(source),
                            symbol,
                            State::from_index(target),
                        );
                    }
                }
            }
        }

        nfa
    }
}

/// The formula that is true for the automata with `num_states` states and symbols below `num_symbols` that agree with
/// `samples`.
pub(crate) fn encode(
    goal: Goal,
    num_states: usize,
    num_symbols: usize,
    samples: &Samples,
) -> Result<(Formula, AutomatonVariables), MinimizationError> {
    let mut formula = Formula::new(goal.logic());
    let transitions = formula.add_variables(num_states * num_symbols, num_states, Block::Outer)?;

    let initial = match goal {
        Goal::DfaBySat => None,
        Goal::NfaBySat | Goal::NfaByQbf => {
            Some(formula.add_variables(1, num_states, Block::Outer)?)
        }
    };

    let automaton = AutomatonVariables {
        num_states,
        num_symbols,
        transitions,
        initial,
        finals: formula.add_variables(1, num_states, Block::Outer)?,
    };

    let Some(initial) = initial else {
        add_deterministic_samples(&mut formula, &automaton, samples)?;
        return Ok((formula, automaton));
    };

    // Some state is initial, since the language is not empty, and it can be state 0.
    formula.add_clause([initial.get(0, 0)]);

    for word in &samples.accepted {
        add_accepting_run(&mut formula, &automaton, initial, word)?;
    }

    if goal == Goal::NfaBySat {
        add_reachable_states(&mut formula, &automaton, initial, &samples.rejected)?;
    } else {
        for word in &samples.rejected {
            add_rejecting_runs(&mut formula, &automaton, initial, word)?;
        }
    }

    Ok((formula, automaton))
}

/// Demands an accepting run on `word`.
fn add_accepting_run(
    formula: &mut Formula,
    automaton: &AutomatonVariables,
    initial: Table,
    word: &[Symbol],
) -> Result<(), MinimizationError> {
    let num_states = automaton.num_states;
    // The state of the run after each prefix of the word.
    let run = formula.add_variables(word.len() + 1, num_states, Block::Outer)?;

    for position in 0..=word.len() {
        formula.add_clause(run.row(position));
    }

    for state in 0..num_states {
        formula.add_clause([-run.get(0, state), initial.get(0, state)]);
        formula.add_clause([-run.get(word.len(), state), automaton.is_final(state)]);
    }

    for (position, &symbol) in word.iter().enumerate() {
        for source in 0..num_states {
            for target in 0..num_states {
                formula.add_clause([
                    -run.get(position, source),
                    -run.get(position + 1, target),
                    automaton.transition(source, symbol, target),
                ]);
            }
        }
    }

    Ok(())
}

#[derive(Debug, Default)]
struct PrefixNode {
    /// The prefixes that are longer by one symbol.
    children: BTreeMap<Symbol, usize>,
    is_accepted: bool,
    is_rejected: bool,
    is_prefix_of_accepted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sample {
    Accepted,
    Rejected,
}

/// The tree of the prefixes of sample words. The first node is the empty one, and a node comes after its parent.
fn prefix_tree<'a>(
    samples: impl IntoIterator<Item = (&'a BTreeSet<Word>, Sample)>,
) -> Vec<PrefixNode> {
    let mut nodes = vec![PrefixNode::default()];

    for (words, sample) in samples {
        for word in words {
            let mut index = 0;

            for symbol in word {
                nodes[index].is_prefix_of_accepted |= sample == Sample::Accepted;
                let next = nodes.len();
                index = *nodes[index].children.entry(*symbol).or_insert(next);

                if index == next {
                    nodes.push(PrefixNode::default());
                }
            }

            let last = &mut nodes[index];

            match sample {
                Sample::Accepted => {
                    last.is_prefix_of_accepted = true;
                    last.is_accepted = true;
                }
                Sample::Rejected => last.is_rejected = true,
            }
        }
    }

    nodes
}

/// Demands that no final state is reachable under one of `words`.
fn add_reachable_states(
    formula: &mut Formula,
    automaton: &AutomatonVariables,
    initial: Table,
    words: &BTreeSet<Word>,
) -> Result<(), MinimizationError> {
    if words.is_empty() {
        return Ok(());
    }

    let prefixes = prefix_tree([(words, Sample::Rejected)]);
    let num_states = automaton.num_states;
    // At least the states reachable under each prefix.
    let reachable = formula.add_variables(prefixes.len(), num_states, Block::Outer)?;

    for state in 0..num_states {
        formula.add_clause([-initial.get(0, state), reachable.get(0, state)]);
    }

    for (index, node) in prefixes.iter().enumerate() {
        for (&symbol, &child) in &node.children {
            for source in 0..num_states {
                for target in 0..num_states {
                    formula.add_clause([
                        -reachable.get(index, source),
                        -automaton.transition(source, symbol, target),
                        reachable.get(child, target),
                    ]);
                }
            }
        }

        if node.is_rejected {
            for state in 0..num_states {
                formula.add_clause([-reachable.get(index, state), -automaton.is_final(state)]);
            }
        }
    }

    Ok(())
}

/// Demands that no run on `word` is accepting. The universal variables choose the run.
fn add_rejecting_runs(
    formula: &mut Formula,
    automaton: &AutomatonVariables,
    initial: Table,
    word: &[Symbol],
) -> Result<(), MinimizationError> {
    let num_states = automaton.num_states;
    let last = num_states - 1;
    let num_bits = num_states.next_power_of_two().trailing_zeros() as usize;

    // The state of the chosen run after each prefix of the word. Each state but the last one is chosen by its binary
    // code, and the last one by all other codes.
    let chosen = formula.add_variables(word.len() + 1, num_states, Block::Inner)?;

    for position in 0..=word.len() {
        let bits = formula.add_variables(1, num_bits, Block::Universal)?;

        for state in 0..last {
            let code = (0..num_bits).map(|index| {
                let bit = bits.get(0, index);
                if (state >> index) & 1 == 1 { bit } else { -bit }
            });

            for bit in code.clone() {
                formula.add_clause([-chosen.get(position, state), bit]);
            }

            let is_chosen = [chosen.get(position, state)];
            formula.add_clause(is_chosen.into_iter().chain(code.map(Literal::neg)));
            formula.add_clause([-chosen.get(position, last), -chosen.get(position, state)]);
        }

        let is_last = [chosen.get(position, last)];
        formula.add_clause(is_last.into_iter().chain(chosen.row(position).take(last)));
    }

    // At least the successors of the chosen state after each prefix.
    let successor = formula.add_variables(word.len(), num_states, Block::Inner)?;

    for (position, &symbol) in word.iter().enumerate() {
        for source in 0..num_states {
            for target in 0..num_states {
                formula.add_clause([
                    -chosen.get(position, source),
                    -automaton.transition(source, symbol, target),
                    successor.get(position, target),
                ]);
            }
        }
    }

    // The run starts in a state that is not initial, goes on to a state that is no successor, or ends in a state that
    // is not final.
    let mut reasons = Vec::with_capacity(num_states * (word.len() + 2));
    let mut add_reason = |formula: &mut Formula,
                          chosen: Literal,
                          allowed: Literal|
     -> Result<(), MinimizationError> {
        let reason = formula.add_variables(1, 1, Block::Inner)?.get(0, 0);
        formula.add_clause([-reason, chosen]);
        formula.add_clause([-reason, -allowed]);
        reasons.push(reason);

        Ok(())
    };

    for state in 0..num_states {
        add_reason(formula, chosen.get(0, state), initial.get(0, state))?;

        for position in 0..word.len() {
            add_reason(
                formula,
                chosen.get(position + 1, state),
                successor.get(position, state),
            )?;
        }

        add_reason(
            formula,
            chosen.get(word.len(), state),
            automaton.is_final(state),
        )?;
    }

    formula.add_clause(reasons);

    Ok(())
}

/// Demands that the automaton is deterministic and agrees with the samples.
///
/// Heule and Verwer color the tree of all prefixes with the states in this way ("Exact DFA Identification Using SAT
/// Solvers"). Here a prefix of rejected words alone may have more than one color, or none if its run does not exist.
fn add_deterministic_samples(
    formula: &mut Formula,
    automaton: &AutomatonVariables,
    samples: &Samples,
) -> Result<(), MinimizationError> {
    let num_states = automaton.num_states;
    let pairs = || {
        (0..num_states).flat_map(|state| (state + 1..num_states).map(move |other| (state, other)))
    };

    for source in 0..num_states {
        for symbol in (0..).map(Symbol::new).take(automaton.num_symbols) {
            for (target, other) in pairs() {
                formula.add_clause([
                    -automaton.transition(source, symbol, target),
                    -automaton.transition(source, symbol, other),
                ]);
            }
        }
    }

    let prefixes = prefix_tree([
        (&samples.accepted, Sample::Accepted),
        (&samples.rejected, Sample::Rejected),
    ]);
    // The state after each prefix. A prefix of a word to accept has exactly one. Any other prefix has at least the
    // state of its run, which need not exist.
    let reached = formula.add_variables(prefixes.len(), num_states, Block::Outer)?;
    formula.add_clause([reached.get(0, 0)]);

    for other in 1..num_states {
        formula.add_clause([-reached.get(0, other)]);
    }

    for (index, node) in prefixes.iter().enumerate() {
        for (&symbol, &child) in &node.children {
            let is_exact = prefixes[child].is_prefix_of_accepted;

            if is_exact {
                formula.add_clause(reached.row(child));
            }

            for target in 0..num_states {
                if is_exact {
                    for other in target + 1..num_states {
                        formula
                            .add_clause([-reached.get(child, target), -reached.get(child, other)]);
                    }
                }

                for source in 0..num_states {
                    let transition = automaton.transition(source, symbol, target);
                    formula.add_clause([
                        -reached.get(index, source),
                        -transition,
                        reached.get(child, target),
                    ]);

                    if is_exact {
                        formula.add_clause([
                            -reached.get(index, source),
                            -reached.get(child, target),
                            transition,
                        ]);
                    }
                }
            }
        }

        if node.is_accepted {
            for state in 0..num_states {
                formula.add_clause([-reached.get(index, state), automaton.is_final(state)]);
            }
        }

        if node.is_rejected {
            for state in 0..num_states {
                formula.add_clause([-reached.get(index, state), -automaton.is_final(state)]);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use mata_core::State;
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// Whether some values of the free variables make the formula true for all values of the universal variables.
    fn is_true(formula: &Formula, values: &mut [Option<bool>]) -> bool {
        let universal: Vec<usize> = formula
            .universal_variables()
            .map(Literal::variable)
            .collect();

        (0..1_u32 << universal.len()).all(|choice| {
            let mut values = values.to_vec();

            for (index, &variable) in universal.iter().enumerate() {
                values[variable] = Some(choice >> index & 1 == 1);
            }

            is_satisfiable(formula, values)
        })
    }

    fn is_satisfiable(formula: &Formula, mut values: Vec<Option<bool>>) -> bool {
        let mut branch = None;
        let mut is_changed = true;

        while is_changed {
            is_changed = false;
            branch = None;

            for clause in formula.clauses() {
                let value = |literal: &Literal| {
                    values[literal.variable()].map(|value| value == literal.is_positive())
                };

                if clause.iter().any(|literal| value(literal) == Some(true)) {
                    continue;
                }

                let mut free = clause.iter().filter(|literal| value(literal).is_none());

                match (free.next(), free.next()) {
                    (None, _) => return false,
                    (Some(only), None) => {
                        values[only.variable()] = Some(only.is_positive());
                        is_changed = true;
                    }
                    (Some(first), Some(_)) => branch = Some(first.variable()),
                }
            }
        }

        branch.is_none_or(|variable| {
            [true, false].into_iter().any(|value| {
                let mut values = values.clone();
                values[variable] = Some(value);

                is_satisfiable(formula, values)
            })
        })
    }

    fn is_accepted(nfa: &Nfa, word: &[Symbol]) -> bool {
        let mut states: BTreeSet<State> = nfa.initial.iter().copied().collect();

        for &symbol in word {
            states = states
                .iter()
                .flat_map(|&state| nfa.delta[state].targets(symbol))
                .copied()
                .collect();
        }

        states.iter().any(|&state| nfa.finals.contains(state))
    }

    /// Whether `nfa` is one of the automata that `goal` is about and agrees with `samples`.
    fn is_solution(goal: Goal, samples: &Samples, nfa: &Nfa) -> bool {
        let is_right_kind = if goal == Goal::DfaBySat {
            nfa.delta
                .posts()
                .iter()
                .flatten()
                .all(|entry| entry.targets().len() == 1)
        } else {
            nfa.initial.contains(State::from(0))
        };

        is_right_kind
            && samples.accepted.iter().all(|word| is_accepted(nfa, word))
            && !samples.rejected.iter().any(|word| is_accepted(nfa, word))
    }

    /// Whether `clauses` hold for the best values of the variables in `order` against the worst values of those that
    /// have the quantifier `a`.
    fn is_won(clauses: &[Vec<i32>], order: &[(usize, &str)], values: &mut Vec<bool>) -> bool {
        let Some((&(variable, quantifier), rest)) = order.split_first() else {
            let is_true = |number: &i32| values[number.unsigned_abs() as usize] == (*number > 0);
            return clauses.iter().all(|clause| clause.iter().any(is_true));
        };

        let mut results = [false, true].into_iter().map(|value| {
            values[variable] = value;
            is_won(clauses, rest, values)
        });

        if quantifier == "a" {
            results.all(|result| result)
        } else {
            results.any(|result| result)
        }
    }

    /// Reads the text of small formulas as a solver does and tries all values.
    #[test]
    fn printed_formulas() {
        let samples = Samples {
            accepted: BTreeSet::new(),
            rejected: BTreeSet::from([Word::new()]),
        };

        for (goal, num_outer) in [
            (Goal::NfaBySat, 8),
            (Goal::DfaBySat, 6),
            (Goal::NfaByQbf, 8),
        ] {
            let (formula, automaton) = encode(goal, 2, 1, &samples).unwrap();
            let text = formula.to_string();
            let mut lines = text.lines();
            let header = lines.next().unwrap();

            let (blocks, clauses) = lines
                .map(|line| line.strip_suffix(" 0").unwrap())
                .partition::<Vec<_>, _>(|line| line.starts_with(['a', 'e']));

            let numbers = |text: &str| {
                let numbers = text.split(' ').map(|number| number.parse().unwrap());
                numbers.collect::<Vec<i32>>()
            };

            let clauses = clauses.into_iter().map(numbers).collect::<Vec<_>>();
            let num_variables = formula.num_variables();
            assert_eq!(header, format!("p cnf {num_variables} {}", clauses.len()));

            let mut order = blocks
                .iter()
                .map(|block| block.split_once(' ').unwrap())
                .flat_map(|(quantifier, text)| {
                    let variables = numbers(text).into_iter();
                    variables.map(move |number| (number.unsigned_abs() as usize, quantifier))
                })
                .collect::<Vec<_>>();

            if order.is_empty() {
                order.extend((1..=num_variables).map(|variable| (variable, "e")));
            }

            assert_eq!(order.len(), num_variables);
            let (outer, inner) = order.split_at(num_outer);
            assert!(
                outer
                    .iter()
                    .copied()
                    .eq((1..=num_outer).map(|variable| (variable, "e")))
            );

            for choice in 0..1_u32 << num_outer {
                let mut values = vec![false; num_variables + 1];
                let mut model = Model::default();

                for (index, number) in (1..).enumerate().take(num_outer) {
                    let is_set = choice >> index & 1 == 1;
                    values[index + 1] = is_set;
                    let literal = Literal::new(number).unwrap();
                    model.extend([if is_set { literal } else { -literal }]);
                }

                let nfa = automaton.decode(&model);
                assert_eq!(
                    is_won(&clauses, inner, &mut values),
                    is_solution(goal, &samples, &nfa),
                    "{goal:?} {nfa:?}"
                );
            }
        }
    }

    /// The formula is true for the variables of an automaton exactly if the automaton agrees with the samples.
    #[test]
    fn formulas_of_random_samples() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);
        let mut num_agreeing = 0;

        for round in 0..1500 {
            let goal = [Goal::NfaBySat, Goal::DfaBySat, Goal::NfaByQbf][round % 3];
            let num_states = rng.random_range(1..=3);
            let mut samples = Samples::default();

            for _ in 0..rng.random_range(0..=3) {
                let len = rng.random_range(0..=if goal == Goal::NfaByQbf { 1 } else { 3 });
                let word: Word = (0..len)
                    .map(|_| Symbol::new(rng.random_range(0..2)))
                    .collect();

                if !samples.rejected.contains(&word) && rng.random_ratio(1, 2) {
                    samples.accepted.insert(word);
                } else if !samples.accepted.contains(&word) {
                    samples.rejected.insert(word);
                }
            }

            let (formula, automaton) = encode(goal, num_states, 2, &samples).unwrap();
            let mut values = vec![None; formula.num_variables() + 1];
            let mut model = Model::default();
            let mut num_outer = 2 * num_states * num_states + num_states;

            if goal != Goal::DfaBySat {
                num_outer += num_states;
            }

            for (number, value) in (1..).zip(&mut values[1..=num_outer]) {
                let is_set = rng.random_ratio(1, if goal == Goal::DfaBySat { 4 } else { 2 });
                *value = Some(is_set);
                let literal = Literal::new(number).unwrap();
                model.extend([if is_set { literal } else { -literal }]);
            }

            let nfa = automaton.decode(&model);

            let is_agreeing = is_solution(goal, &samples, &nfa);
            num_agreeing += usize::from(is_agreeing);

            assert_eq!(
                is_true(&formula, &mut values),
                is_agreeing,
                "{goal:?} {samples:?} {nfa:?}"
            );
        }

        assert!(num_agreeing > 300, "{num_agreeing}");
    }
}
