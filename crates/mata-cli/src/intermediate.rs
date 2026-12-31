// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! Sections of the `.mata` format that are not automata yet, for `intermediate:`, `nfa:construct` and
//! `nft:construct`.
use std::collections::HashMap;
use std::fmt::{self, Display};

use indexmap::IndexSet;
use mata::alphabet::{AlphabetError, NameToSymbol};
use mata::mintermization::Mintermization;
use mata::nfa::NfaReader;
use mata::nft::NftBuilder;
use mata::parser::{
	AlphabetKind, AutomatonKind, Formula, IntermediateAutomaton, NamedLevels, NamedToken,
	NamingScheme, Node, Operand, ParseError, Root, Section, Sections, StateNames,
};
use mata::{Alphabet, Level, Nfa, Nft, Symbol};

use crate::nft::{MAX_LEVELS, unwound};
use crate::read::{invalid, invalid_named, level_error};

/// An alphabet where a new name that is a number stays the name of its symbol, so that the numbers of minterms read
/// back as names.
struct KeptNumbers(Alphabet);

impl NameToSymbol for KeptNumbers {
	fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
		let alphabet = &mut self.0;

		let unused = name.parse().ok().map(Symbol::new).filter(|&symbol| {
			symbol.value().to_string() == name
				&& symbol < Symbol::DONT_CARE
				&& !alphabet.contains(symbol)
		});

		match unused {
			Some(symbol) if alphabet.symbol(name).is_none() => {
				alphabet.insert_named(name, symbol)?;
				Ok(symbol)
			}
			_ => alphabet.symbol_of(name),
		}
	}
}

/// A section with its names recognized. The levels of a transducer are still texts.
pub(crate) struct Intermediate {
	automaton: IntermediateAutomaton<'static>,
	/// The values of the key `%Levels`, without the markers of the states.
	levels: Vec<String>,
	/// The values of the key `%LevelsNum`, if there is this key.
	num_levels: Option<Vec<String>>,
}

impl From<IntermediateAutomaton<'static>> for Intermediate {
	fn from(automaton: IntermediateAutomaton<'static>) -> Intermediate {
		Intermediate {
			automaton,
			levels: Vec::new(),
			num_levels: None,
		}
	}
}

impl Intermediate {
	fn new(section: &Section<'_>) -> Result<Intermediate, ParseError> {
		let kind = section.kind.parse()?;
		// The namings have to cover the states of a transducer too, as if it was an NFA.
		let mut automaton = IntermediateAutomaton::from_keys(
			AutomatonKind::Nfa,
			section.kind.parse()?,
			&section.keys,
		)?;

		let mut levels = Vec::new();
		let mut num_levels = None;

		if kind == AutomatonKind::Nft {
			for value in section.keys.get("Levels").into_iter().flatten() {
				levels.push(automaton.namings.unmarked_level(value)?.to_owned());
			}

			num_levels = section
				.keys
				.get("LevelsNum")
				.map(|values| values.iter().map(ToString::to_string).collect());
		}

		for tokens in section.lines() {
			let line = tokens
				.iter()
				.copied()
				.map(NamedToken::from)
				.collect::<Vec<_>>();

			let transition = automaton
				.read_transition(&line)
				.map_err(|error| of_kind(error, kind))?;

			automaton.transitions.push(transition);
		}

		automaton.kind = kind;

		Ok(Intermediate {
			automaton: automaton.into_owned(),
			levels,
			num_levels,
		})
	}

	pub(crate) fn is_nfa(&self) -> bool {
		self.automaton.kind == AutomatonKind::Nfa
	}

	/// Fails unless the transitions have symbols, with the given reason if they have intervals.
	fn check_alphabet(&self, no_intervals: impl Display) -> Result<(), String> {
		match self.automaton.alphabet {
			AlphabetKind::Explicit => Ok(()),
			AlphabetKind::Bitvector => Err(
				"the intermediate automaton has a bit-vector alphabet; mintermize it first".into(),
			),
			AlphabetKind::Intervals => Err(invalid(no_intervals)),
		}
	}

	pub(crate) fn construct_nfa(&self, alphabet: &mut Alphabet) -> Result<Nfa, String> {
		if !self.is_nfa() {
			return Err("the intermediate automaton is not an NFA".into());
		}

		self.check_alphabet("construct: expecting type \"NFA\"")?;

		let mut names = KeptNumbers(alphabet.clone());
		let nfa = NfaReader::new()
			.read_automaton(&self.automaton, &mut names)
			.map_err(|error| invalid_named(&error))?;

		*alphabet = names.0;

		Ok(nfa.automaton)
	}

	pub(crate) fn construct_nft(&self, alphabet: &mut Alphabet) -> Result<Nft, String> {
		if self.is_nfa() {
			return Err("the intermediate automaton is not an NFT".into());
		}

		self.check_alphabet(ParseError::UnsupportedNft)?;

		let NamedLevels { num_levels, levels } =
			NamedLevels::from_values(&self.levels, self.num_levels.as_deref()).map_err(invalid)?;
		let mut names = KeptNumbers(alphabet.clone());
		let mut builder = NftBuilder::new(num_levels, StateNames::default(), &mut names);
		self.add_to(&mut builder, &levels).map_err(invalid)?;

		if num_levels > MAX_LEVELS {
			return Err(invalid(format!(
				"{num_levels} levels are more than the {MAX_LEVELS} supported"
			)));
		}

		let nft = builder
			.build()
			.map_err(|error| invalid(level_error(&error)))?;

		*alphabet = names.0;

		Ok(unwound(nft.automaton))
	}

	fn add_to(
		&self,
		builder: &mut NftBuilder<'_, KeptNumbers>,
		levels: &[(&str, Level)],
	) -> Result<(), ParseError> {
		for name in self.automaton.initial_names() {
			builder.add_initial(name)?;
		}

		let last_levels = levels.iter().copied().collect::<HashMap<_, _>>();

		for &(name, level) in levels {
			let last = last_levels[name];

			if level != last {
				return Err(ParseError::SeveralLevels {
					state: name.to_owned(),
					levels: [level, last],
				});
			}

			builder.add_level(name, level)?;
		}

		for transition in &self.automaton.transitions {
			let (Root::And(symbol, target) | Root::Or(symbol, target)) =
				transition.formula.view().root()
			else {
				return Err(ParseError::MissingSymbol {
					line: transition.formula.to_string(),
				});
			};
			builder.add_transition(
				transition.source.name(),
				symbol.root_name(),
				target.root_name(),
			)?;
		}

		let Some(finals) = &self.automaton.final_formula else {
			return Ok(());
		};

		// An error shows the names without their markers.
		let unmarked = finals.view().postfix().map(|node| match node {
			Node::Operand(state) => Node::Operand(Operand::new(state.name(), state.kind())),
			Node::Operator(operator) => Node::Operator(*operator),
		});

		if let Some(finals) = Formula::from_postfix(unmarked)? {
			builder.add_finals(&finals.view().try_into()?)?;
		}

		Ok(())
	}
}

/// Prints what was read, not the `.mata` format.
impl Display for Intermediate {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let automaton = &self.automaton;
		let kind = match automaton.kind {
			AutomatonKind::Nfa => "NFA",
			AutomatonKind::Nft => "Unknown",
		};

		let alphabet = match automaton.alphabet {
			AlphabetKind::Explicit => 0,
			AlphabetKind::Bitvector => 1,
			AlphabetKind::Intervals => 3,
		};

		let [states, symbols, nodes] = [
			&automaton.namings.states,
			&automaton.namings.symbols,
			&automaton.namings.nodes,
		]
		.map(|naming| match naming.scheme {
			NamingScheme::Auto => 0,
			NamingScheme::Marked => 1,
			NamingScheme::Enumerated => 2,
			NamingScheme::Chars => 3,
			NamingScheme::Utf8 => 4,
		});

		writeln!(f, "Intermediate automaton type {kind}")?;
		writeln!(
			f,
			"Naming - state: {states} symbol: {symbols} node: {nodes}"
		)?;
		writeln!(f, "Alphabet {alphabet}")?;
		write_states(f, "Initial", automaton.initial_formula.as_ref())?;
		write_states(f, "Final", automaton.final_formula.as_ref())?;

		writeln!(f, "Transitions: ")?;
		for transition in &automaton.transitions {
			writeln!(f, "{} -> {}", transition.source.token(), transition.formula)?;
		}

		writeln!(f)
	}
}

pub(crate) fn parse_all(text: &str) -> Result<Vec<Intermediate>, String> {
	let sections = Sections::new(text)
		.collect::<Result<Vec<_>, _>>()
		.map_err(invalid)?;

	sections
		.iter()
		.filter(|section| section.kind.contains("FA") || section.kind.contains("FT"))
		.map(|section| Intermediate::new(section).map_err(invalid))
		.collect()
}

/// Replaces the formulas over bits by symbols that stand for the same minterms in all results.
pub(crate) fn mintermize_all(automata: &[&Intermediate]) -> Result<Vec<Intermediate>, String> {
	let is_mintermizable = |automaton: &IntermediateAutomaton<'_>| {
		automaton.kind == AutomatonKind::Nfa && automaton.alphabet == AlphabetKind::Bitvector
	};

	let automata = automata
		.iter()
		.map(|section| &section.automaton)
		.collect::<Vec<_>>();

	if let Some(index) = automata
		.iter()
		.position(|automaton| !is_mintermizable(automaton))
	{
		return Err(format!(
			"automaton {index} is not an NFA or AFA with a bit-vector alphabet"
		));
	}

	let mintermized = Mintermization::new()
		.mintermize_all(&automata)
		.map_err(invalid)?;

	Ok(mintermized.into_iter().map(Intermediate::from).collect())
}

/// The error for an automaton of kind `automaton_kind`.
fn of_kind(mut error: ParseError, automaton_kind: AutomatonKind) -> ParseError {
	if let ParseError::ExplicitTransition { kind, .. }
	| ParseError::OperatorInTransition { kind, .. } = &mut error
	{
		*kind = automaton_kind;
	}

	error
}

/// Writes the names in `formula`, each of them once.
fn write_states(
	f: &mut fmt::Formatter<'_>,
	what: &str,
	formula: Option<&Formula<'_>>,
) -> fmt::Result {
	let names = formula
		.iter()
		.flat_map(|formula| formula.view().operands())
		.map(Operand::name)
		.collect::<IndexSet<_>>();

	write!(f, "{what} states: ")?;
	for name in names {
		write!(f, "{name} ")?;
	}

	writeln!(f)
}
