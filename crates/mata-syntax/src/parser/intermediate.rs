//! Automata as they are written in the `.mata` format, with formulas in place of transitions.
//!
//! The source state of a line is read alone, and the rest becomes one formula, the conjunction of the symbols and the
//! target state. Only the kinds of the names are found out here. They get no numbers.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use indexmap::IndexSet;

use super::formula::{FormulaReader, Item};
use super::section::Position;
use super::{
    Formula, FormulaRef, Keys, NamedToken, Naming, NamingScheme, Namings, Node, Operand,
    OperandKind, Operator, ParseError, Quotes, Root, Section, Sections,
};

/// The kind of an automaton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AutomatonKind {
    /// A nondeterministic finite automaton.
    Nfa,
    /// A nondeterministic finite transducer.
    Nft,
}

/// Reads the kind from the type of a section, such as `NFA-bits`.
impl FromStr for AutomatonKind {
    type Err = ParseError;

    fn from_str(kind: &str) -> Result<AutomatonKind, ParseError> {
        if kind.contains("NFA") {
            Ok(AutomatonKind::Nfa)
        } else if kind.contains("NFT") {
            Ok(AutomatonKind::Nft)
        } else {
            Err(ParseError::UnknownKind {
                kind: kind.to_owned(),
            })
        }
    }
}

impl fmt::Display for AutomatonKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl AutomatonKind {
    /// The start of the types of its sections.
    pub(super) const fn name(self) -> &'static str {
        match self {
            AutomatonKind::Nfa => "NFA",
            AutomatonKind::Nft => "NFT",
        }
    }

    /// Whether a section of type `name` is an automaton of this kind whose symbols are names.
    #[doc(hidden)]
    #[must_use]
    pub fn is_explicit_type(self, name: &str) -> bool {
        name.strip_prefix(self.name())
            .is_some_and(|suffix| matches!(suffix, "" | "-explicit"))
    }

    /// How a token is read where only a state can be.
    fn state_position(self) -> Position {
        match self {
            AutomatonKind::Nfa => Position::State,
            AutomatonKind::Nft => Position::AnyState,
        }
    }
}

/// What the symbols of an automaton are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlphabetKind {
    /// Names. This is the default.
    #[default]
    Explicit,
    /// Vectors of bits. Transitions have formulas over the bits.
    Bitvector,
    /// Intervals of numbers.
    Intervals,
}

/// Reads the kind from the type of a section, such as `NFA-bits`. A type without a suffix is
/// [`Explicit`](AlphabetKind::Explicit).
impl FromStr for AlphabetKind {
    type Err = ParseError;

    fn from_str(kind: &str) -> Result<AlphabetKind, ParseError> {
        match kind.split_once('-').map(|(_, suffix)| suffix) {
            None | Some("explicit") => Ok(AlphabetKind::Explicit),
            Some("bits") => Ok(AlphabetKind::Bitvector),
            Some("intervals") => Ok(AlphabetKind::Intervals),
            Some(suffix) => Err(ParseError::UnknownAlphabet {
                suffix: suffix.to_owned(),
            }),
        }
    }
}

/// A transition with the source state on the left and a formula on the right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition<'a> {
    /// The source state.
    pub source: Operand<'a>,
    /// The conjunction of the symbols and the target.
    pub formula: Formula<'a>,
}

impl<'a> Transition<'a> {
    /// The formula over the symbols and the target state. `None` if the transition is not of this form.
    #[must_use]
    pub fn symbols_and_target(&self) -> Option<(FormulaRef<'_, 'a>, &Operand<'a>)> {
        match self.formula.view().root() {
            Root::And(symbols, target) if self.source.kind() != OperandKind::Syntax => {
                Some((symbols, target.as_operand()?))
            }
            _ => None,
        }
    }
}

/// What a part of the formula of the final states describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Named,
    AllBut,
}

/// The final states of an automaton, given by names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FinalStates<'f> {
    /// The states with these names.
    Named(Vec<&'f str>),
    /// All states but those with these names.
    AllBut(Vec<&'f str>),
}

/// The states that a formula describes. The error is [`UnsupportedFinal`](ParseError::UnsupportedFinal) unless the
/// formula is a list or a disjunction of states, a conjunction of negated ones, or a constant.
impl<'f, 'a> TryFrom<FormulaRef<'f, 'a>> for FinalStates<'f> {
    type Error = ParseError;

    fn try_from(formula: FormulaRef<'f, 'a>) -> Result<FinalStates<'f>, ParseError> {
        FinalStates::of_supported(formula).ok_or_else(|| ParseError::UnsupportedFinal {
            formula: formula.to_string(),
        })
    }
}

impl<'f> FinalStates<'f> {
    /// The states that `formula` describes. `None` if it is of no supported form.
    fn of_supported(formula: FormulaRef<'f, '_>) -> Option<FinalStates<'f>> {
        if let Some(operand) = formula.as_operand() {
            match operand.kind() {
                OperandKind::True => return Some(FinalStates::AllBut(Vec::new())),
                OperandKind::False => return Some(FinalStates::Named(Vec::new())),
                _ => {}
            }
        }

        // The formula is read from its operands up, without recursion.
        let mut parts = Vec::new();

        for node in formula.postfix() {
            let part = match node {
                Node::Operand(operand) => match operand.kind() {
                    OperandKind::True | OperandKind::False => return None,
                    _ => Part::Named,
                },
                Node::Operator(Operator::Not) => {
                    parts.pop().filter(|part| *part == Part::Named)?;
                    Part::AllBut
                }
                Node::Operator(operator) => {
                    let part = match operator {
                        Operator::Or => Part::Named,
                        _ => Part::AllBut,
                    };

                    if [parts.pop()?, parts.pop()?] != [part, part] {
                        return None;
                    }

                    part
                }
            };

            parts.push(part);
        }

        let names = formula.operands().map(Operand::name).collect();
        match parts.pop()? {
            Part::Named => Some(FinalStates::Named(names)),
            Part::AllBut => Some(FinalStates::AllBut(names)),
        }
    }
}

/// An automaton read from a section of the `.mata` format.
///
/// The names borrow from the text. The states are in the order of the text, and nothing is numbered yet. The levels of
/// a transducer are not read, they are only in the keys of its [`Section`].
///
/// ```
/// use mata_syntax::parser::{IntermediateAutomaton, ParseError, Quotes};
///
/// let text = "@NFA-bits\n%Initial q0\n%Final q1\nq0 a0 & !a1 q1\n";
/// let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop)?;
///
/// let transition = &automata[0].transitions[0];
/// let (symbols, target) = transition.symbols_and_target().unwrap();
/// assert_eq!(transition.source.name(), "0");
/// assert_eq!(symbols.to_string(), "a0 & !a1");
/// assert_eq!(target.name(), "1");
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntermediateAutomaton<'a> {
    /// The kind of the automaton.
    pub kind: AutomatonKind,
    /// What the symbols are.
    pub alphabet: AlphabetKind,
    /// How the names were recognized.
    pub namings: Namings<'a>,
    /// The formula of the initial states, usually their disjunction. `None` if there are none.
    pub initial_formula: Option<Formula<'a>>,
    /// The formula of the final states. `None` if there are none. [`final_states`](Self::final_states) gives its
    /// meaning.
    pub final_formula: Option<Formula<'a>>,
    /// The transitions.
    pub transitions: Vec<Transition<'a>>,
}

impl<'a> IntermediateAutomaton<'a> {
    /// Reads the automaton in `section`. Names in quotes on the body lines keep the quotes if `quotes` says so.
    ///
    /// The states of a transducer are told by position, so its namings do not have to cover them.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the section is not an automaton or is malformed.
    pub fn from_section(
        section: &Section<'a>,
        quotes: Quotes,
    ) -> Result<IntermediateAutomaton<'a>, ParseError> {
        let kind = section.kind.parse()?;
        let alphabet = section.kind.parse()?;
        let mut automaton = IntermediateAutomaton::from_keys(kind, alphabet, &section.keys)?;
        automaton.transitions.reserve_exact(section.lines().len());

        let mut reader = FormulaReader::new();
        let mut line = Vec::new();

        for tokens in section.lines() {
            line.clear();
            line.extend(tokens.iter().map(|&token| NamedToken::new(token, quotes)));

            let transition = automaton.read_transition_with(&line, &mut reader)?;
            automaton.transitions.push(transition);
        }

        Ok(automaton)
    }

    /// Reads an automaton without transitions from the keys of a section.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if a key or its values are malformed.
    pub fn from_keys(
        kind: AutomatonKind,
        alphabet: AlphabetKind,
        keys: &Keys<'a>,
    ) -> Result<IntermediateAutomaton<'a>, ParseError> {
        let mut automaton = IntermediateAutomaton {
            kind,
            alphabet,
            namings: Namings::from_keys(keys, kind)?,
            initial_formula: None,
            final_formula: None,
            transitions: Vec::new(),
        };

        let mut reader = FormulaReader::new();
        // The final states come first, as the keys are in alphabetical order.
        if let Some(names) = keys.get("Final") {
            automaton.final_formula = automaton.namings.read_states(names, kind, &mut reader)?;
        }

        if let Some(names) = keys.get("Initial") {
            automaton.initial_formula = automaton.namings.read_states(names, kind, &mut reader)?;
        }

        if kind == AutomatonKind::Nfa {
            automaton.namings.check()?;
        }

        Ok(automaton)
    }

    /// Reads all automata in `text`. Sections of other types are skipped.
    ///
    /// # Errors
    ///
    /// The first [`ParseError`] of the sections, or else the first one of the automata in them.
    pub fn parse_all(
        text: &'a str,
        quotes: Quotes,
    ) -> Result<Vec<IntermediateAutomaton<'a>>, ParseError> {
        let sections = Sections::new(text).collect::<Result<Vec<_>, _>>()?;

        sections
            .iter()
            .filter(|section| section.kind.contains("FA") || section.kind.contains("FT"))
            .map(|section| IntermediateAutomaton::from_section(section, quotes))
            .collect()
    }

    /// The same automaton with its own copy of the names, for keeping it longer than the text.
    #[must_use]
    pub fn into_owned(self) -> IntermediateAutomaton<'static> {
        let transitions = self.transitions.into_iter().map(|transition| Transition {
            source: transition.source.into_owned(),
            formula: transition.formula.into_owned(),
        });

        IntermediateAutomaton {
            kind: self.kind,
            alphabet: self.alphabet,
            namings: self.namings.into_owned(),
            initial_formula: self.initial_formula.map(Formula::into_owned),
            final_formula: self.final_formula.map(Formula::into_owned),
            transitions: transitions.collect(),
        }
    }

    /// The type of a section with the automaton, such as `NFA-bits`.
    #[doc(hidden)]
    #[must_use]
    pub fn section_kind(&self) -> String {
        let alphabet = match self.alphabet {
            AlphabetKind::Explicit => "explicit",
            AlphabetKind::Bitvector => "bits",
            AlphabetKind::Intervals => "intervals",
        };

        format!("{}-{alphabet}", self.kind)
    }

    /// The names in the formula of the initial states, in their order.
    #[doc(hidden)]
    pub fn initial_names(&self) -> impl Iterator<Item = &str> {
        self.initial_formula
            .iter()
            .flat_map(|formula| formula.view().operands())
            .map(Operand::name)
    }

    /// The final states by their names.
    ///
    /// # Errors
    ///
    /// [`UnsupportedFinal`](ParseError::UnsupportedFinal) unless the formula is a list or a disjunction of states, a
    /// conjunction of negated ones, or a constant.
    pub fn final_states(&self) -> Result<FinalStates<'_>, ParseError> {
        self.final_formula
            .as_ref()
            .map_or(Ok(FinalStates::Named(Vec::new())), |formula| {
                formula.view().try_into()
            })
    }

    /// Reads the transition on the body line `line` as the namings of the automaton say. The automaton does not get it.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the line is not a transition.
    pub fn read_transition(&self, line: &[NamedToken<'a>]) -> Result<Transition<'a>, ParseError> {
        self.read_transition_with(line, &mut FormulaReader::new())
    }

    /// Reads the transition on the body line `line` with `reader`, which keeps its memory.
    #[inline]
    fn read_transition_with(
        &self,
        line: &[NamedToken<'a>],
        reader: &mut FormulaReader<'a>,
    ) -> Result<Transition<'a>, ParseError> {
        // The source is not a part of the formula, and a conjunction may be added.
        reader.reserve(line.len());
        let source = self.read_line(line, reader)?;
        let formula = reader.finish()?.expect("a transition has a target");

        Ok(Transition { source, formula })
    }

    /// Reads the formula of the transition on the body line `line` with `reader` and returns the source.
    fn read_line(
        &self,
        line: &[NamedToken<'a>],
        reader: &mut FormulaReader<'a>,
    ) -> Result<Operand<'a>, ParseError> {
        let text = || {
            let names = line.iter().map(NamedToken::name).collect::<Vec<_>>();
            format!("[{}]", names.join(", "))
        };
        let read = |token: &NamedToken<'a>, position| {
            let item = self.namings.item(token, position);
            item.ok_or_else(|| ParseError::UnknownToken {
                token: token.name().to_owned(),
            })
        };

        let [source, symbols @ .., target] = line else {
            return Err(ParseError::ShortTransition {
                line: text(),
                num_tokens: line.len(),
            });
        };

        let source = match read(source, self.kind.state_position())? {
            Item::Operand(recognized) => Operand::recognized(source.to_name(), recognized),
            _ => Operand::new(source.to_name(), OperandKind::Syntax),
        };

        let has_conjunction = line[line.len() - 2] == NamedToken::Plain("&");

        if has_conjunction || self.alphabet == AlphabetKind::Bitvector {
            for symbol in symbols {
                let item = read(symbol, Position::Formula)?;
                reader.read(symbol.to_name(), item)?;
            }
        } else {
            let [symbol] = symbols else {
                return Err(ParseError::ExplicitTransition {
                    kind: self.kind,
                    line: text(),
                    num_tokens: line.len(),
                });
            };

            if let Some(operator) = line[..2].iter().find(|token| token.is_syntax()) {
                return Err(ParseError::OperatorInTransition {
                    kind: self.kind,
                    line: text(),
                    operator: operator.name().to_owned(),
                });
            }

            reader.push_operand(Operand::new(symbol.to_name(), OperandKind::Symbol));
        }

        if has_conjunction {
            let item = read(target, self.kind.state_position())?;
            reader.read(target.to_name(), item)?;
            reader.close()?;
        } else {
            reader.close()?;
            let item = read(target, self.kind.state_position())?;
            reader.push(target.to_name(), item);
            reader.push_operator(Operator::And, "&".into());
        }

        Ok(source)
    }
}

/// Prints a summary with the names of the initial and final states and the formulas of the transitions.
impl fmt::Display for IntermediateAutomaton<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Intermediate automaton of type {}", self.section_kind())?;
        writeln!(
            f,
            "Naming of states: {}, symbols: {}, nodes: {}",
            self.namings.states.scheme, self.namings.symbols.scheme, self.namings.nodes.scheme
        )?;

        for (title, formula) in [
            ("Initial", &self.initial_formula),
            ("Final", &self.final_formula),
        ] {
            let operands = formula.iter().flat_map(|formula| formula.view().operands());
            write!(f, "{title} states: ")?;
            for name in operands.map(Operand::name).collect::<IndexSet<_>>() {
                write!(f, "{name} ")?;
            }

            writeln!(f)?;
        }

        writeln!(f, "Transitions: ")?;
        for transition in &self.transitions {
            let source = transition.source.token();
            writeln!(f, "{source} -> {}", transition.formula)?;
        }

        writeln!(f)
    }
}

/// Transitions of one automaton whose formulas share their memory.
#[doc(hidden)]
#[derive(Debug)]
pub struct TransitionBlock<'t, 'a> {
    automaton: &'t IntermediateAutomaton<'a>,
    /// The formulas, one after another.
    formulas: FormulaReader<'a>,
    /// The sources with the ends of the formulas.
    sources: Vec<(Operand<'a>, usize)>,
}

impl<'t, 'a> TransitionBlock<'t, 'a> {
    /// Without any transition of `automaton`, but with room for `num_transitions` from `num_tokens` tokens.
    #[must_use]
    pub fn with_capacity(
        automaton: &'t IntermediateAutomaton<'a>,
        num_transitions: usize,
        num_tokens: usize,
    ) -> TransitionBlock<'t, 'a> {
        let mut formulas = FormulaReader::new();
        formulas.reserve(num_tokens);

        TransitionBlock {
            automaton,
            formulas,
            sources: Vec::with_capacity(num_transitions),
        }
    }

    /// Adds the transition on the body line `line`, read as the namings of the automaton say.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the line is not a transition.
    pub fn read(&mut self, line: &[NamedToken<'a>]) -> Result<(), ParseError> {
        let source = self.automaton.read_line(line, &mut self.formulas)?;
        let end = self.formulas.end()?;
        self.sources.push((source, end));

        Ok(())
    }

    /// The sources and the formulas.
    pub fn iter(&self) -> impl Iterator<Item = (&Operand<'a>, FormulaRef<'_, 'a>)> {
        let mut start = 0;

        self.sources.iter().map(move |(source, end)| {
            let formula = self.formulas.formula(start..*end);
            start = *end;

            (source, formula)
        })
    }
}

impl<'a> Namings<'a> {
    /// Reads the formula of the initial or final states. States without any operator are a disjunction.
    fn read_states(
        &self,
        names: &[Cow<'a, str>],
        kind: AutomatonKind,
        reader: &mut FormulaReader<'a>,
    ) -> Result<Option<Formula<'a>>, ParseError> {
        let item = |name| self.item(&NamedToken::Plain(name), kind.state_position());
        let is_list = !names
            .iter()
            .any(|name| matches!(item(name), Some(Item::Operator(_))));

        for name in names {
            let item = item(name).ok_or_else(|| ParseError::UnknownToken {
                token: name.clone().into_owned(),
            })?;
            reader.read(name.clone(), item)?;

            if is_list && reader.has_two_formulas() {
                reader.push_operator(Operator::Or, "|".into());
            }
        }

        reader.close()?;

        reader.finish()
    }
}

impl<'a> Formula<'a> {
    /// Reads the formula of the initial or final states of an automaton without namings, where every name is one of a
    /// state and keeps its marker. `None` if there are no names.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the formula is malformed.
    #[doc(hidden)]
    pub fn of_states(names: &[Cow<'a, str>]) -> Result<Option<Formula<'a>>, ParseError> {
        let namings = Namings {
            states: Naming {
                scheme: NamingScheme::Auto,
                ..Naming::default()
            },
            ..Namings::default()
        };

        namings.read_states(names, AutomatonKind::Nfa, &mut FormulaReader::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same formulas as those of the transitions read alone.
    #[test]
    fn transitions_of_a_block() -> Result<(), ParseError> {
        let text = "@NFA-bits\n%Alphabet-auto\n\
            q0 \"&\" | \"A 1\" q1\n\"q 1\" a1 & q0\nq2 !a2 q0\n";
        let section = Sections::new(text).next().unwrap()?;
        let automaton = IntermediateAutomaton::from_section(&section, Quotes::Drop)?;
        let mut block = TransitionBlock::with_capacity(&automaton, 3, 10);

        for tokens in section.lines() {
            let line = tokens
                .iter()
                .copied()
                .map(NamedToken::from)
                .collect::<Vec<_>>();

            block.read(&line)?;
        }

        let transitions = automaton
            .transitions
            .iter()
            .map(|transition| (&transition.source, transition.formula.view()));

        assert_eq!(automaton.transitions.len(), 3);
        assert!(block.iter().eq(transitions));

        Ok(())
    }
}
