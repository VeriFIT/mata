// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! Automata from texts in the `.mata` format. A text that cannot be read leaves the alphabet as it was.
use std::fmt::Display;
use std::iter;

use mata::nfa::NfaReader;
use mata::nft::NftReader;
use mata::parser::{AutomatonKind, Lines, ParseError, Section, Sections};
use mata::{Alphabet, LevelError, Nfa, Nft};

use crate::intermediate;
use crate::nft::{MAX_LEVELS, unwound};

/// All automata in `text`. Those with formulas over bits share their minterms.
pub(crate) fn nfas(text: &str, alphabet: &mut Alphabet) -> Result<Vec<Nfa>, String> {
	let mut extended = alphabet.clone();
	let nfas = NfaReader::new()
		.read_all(text, &mut extended)
		.map_err(|error| why_not_nfas(text, &error, alphabet))?;

	*alphabet = extended;

	Ok(nfas.into_iter().map(|named| named.automaton).collect())
}

pub(crate) fn nfa(text: &str, alphabet: &mut Alphabet) -> Result<Nfa, String> {
	only("automaton", nfas(text, alphabet)?)
}

/// All transducers in `text`, without jumps.
pub(crate) fn nfts(text: &str, alphabet: &mut Alphabet) -> Result<Vec<Nft>, String> {
	let mut extended = alphabet.clone();
	let nfts = NftReader::new()
		.read_all(text, &mut extended)
		.ok()
		.filter(|nfts| {
			nfts.iter()
				.all(|named| named.automaton.levels().num_levels() <= MAX_LEVELS)
		})
		.ok_or_else(|| why_not_nfts(text, alphabet))?;

	*alphabet = extended;

	Ok(nfts
		.into_iter()
		.map(|named| unwound(named.automaton))
		.collect())
}

pub(crate) fn nft(text: &str, alphabet: &mut Alphabet) -> Result<Nft, String> {
	only("transducer", nfts(text, alphabet)?)
}

fn only<A>(what: &str, automata: Vec<A>) -> Result<A, String> {
	let [automaton] = <[A; 1]>::try_from(automata)
		.map_err(|automata| invalid(format!("expected one {what}, found {}", automata.len())))?;

	Ok(automaton)
}

pub(crate) fn invalid(reason: impl Display) -> String {
	format!("invalid .mata input: {reason}")
}

/// The error for an automaton whose symbols are names.
pub(crate) fn invalid_named(error: &ParseError) -> String {
	match error {
		// An operator in place of the source state.
		ParseError::MalformedTransition { .. } => invalid("Invalid transition"),
		_ => invalid(error),
	}
}

/// What to say about `text`, from which reading all automata gave `error`.
fn why_not_nfas(text: &str, error: &ParseError, alphabet: &Alphabet) -> String {
	let mut alphabet = alphabet.clone();
	let mut lines = Lines::new(text);
	// Formulas over bits are read before everything else.
	let (bits, others): (Vec<_>, Vec<_>) = iter::from_fn(|| lines.next_section())
		.enumerate()
		.partition(|&(_, section)| is_bits(section));

	bits.into_iter()
		.chain(others)
		.find_map(|(index, section)| why_not_nfa(index + 1, section, &mut alphabet))
		.unwrap_or_else(|| invalid(error))
}

/// Whether the symbols of `section` are formulas over bits.
fn is_bits(section: &str) -> bool {
	match Lines::new(section).next_kind() {
		Ok(kind) => kind == Some("NFA-bits"),
		Err(ParseError::AfterType { line, .. }) => line.starts_with("@NFA-bits"),
		Err(_) => false,
	}
}

/// What to say about the section with the number `number`. `None` if it is an automaton.
fn why_not_nfa(number: usize, section: &str, alphabet: &mut Alphabet) -> Option<String> {
	let error = NfaReader::new().read(section, alphabet).err()?;

	if !matches!(error, ParseError::WrongKind { .. }) {
		return Some(if is_bits(section) {
			invalid(error)
		} else {
			invalid_named(&error)
		});
	}

	// A mistake in the section comes before its type.
	let error = match intermediate::parse_all(section).as_deref() {
		Err(error) => error.clone(),
		Ok([section]) if section.is_nfa() => section.construct_nfa(alphabet).err()?,
		Ok(_) => invalid(format!("section {number} does not describe an NFA")),
	};

	Some(error)
}

/// What to say about `text`, from which not all transducers can be read.
fn why_not_nfts(text: &str, alphabet: &Alphabet) -> String {
	let mut alphabet = alphabet.clone();
	let sections = match Sections::new(text).collect::<Result<Vec<_>, _>>() {
		Ok(sections) => sections,
		Err(error) => return invalid(error),
	};
	let mut lines = Lines::new(text);
	let texts = iter::from_fn(|| lines.next_section());

	for (index, (section, text)) in sections.iter().zip(texts).enumerate() {
		let number = index + 1;

		if !AutomatonKind::Nft.is_explicit_type(section.kind) {
			return invalid(format!(
				"section {number} is '@{}', not an explicit NFT ('@NFT-explicit')",
				section.kind
			));
		}

		let read = check_levels(section).and_then(|()| {
			NftReader::new()
				.read(text, &mut alphabet)
				.map(|_| ())
				.map_err(|error| match error {
					ParseError::Level(error) => level_error(&error),
					error => error.to_string(),
				})
		});
		if let Err(error) = read {
			return invalid(format!("section {number}: {error}"));
		}
	}

	invalid("the transducers cannot be read")
}

/// Checks that the values of the keys with levels are numbers for at most [`MAX_LEVELS`] levels.
fn check_levels(section: &Section<'_>) -> Result<(), String> {
	let check_number = |what: &str, text: &str, max: usize| {
		if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
			return Err(format!("{what} '{text}' is not a number"));
		}

		if text.len() <= 10 && text.parse().is_ok_and(|number: usize| number <= max) {
			Ok(())
		} else {
			Err(format!(
				"{what} {text} is more than the {MAX_LEVELS} supported levels allow"
			))
		}
	};
	let values = |key| section.keys.get(key).into_iter().flatten();

	for value in values("LevelsNum") {
		check_number("%LevelsNum", value, MAX_LEVELS)?;
	}

	for value in values("Levels") {
		// The reader reports a value without a colon.
		if let Some((_, level)) = value.rsplit_once(':') {
			check_number(&format!("%Levels {value}: level"), level, MAX_LEVELS - 1)?;
		}
	}

	Ok(())
}

/// What to say about states or transitions on the wrong levels.
pub(crate) fn level_error(error: &LevelError) -> String {
	match error {
		LevelError::OutOfRange {
			state,
			level,
			num_levels,
		} => format!(
			"state {} has level {level}, but there are only {num_levels} levels",
			state.index()
		),
		LevelError::Initial { state, level } | LevelError::Final { state, level } => format!(
			"initial and final states must have level 0, but state {} has level {level}",
			state.index()
		),
		LevelError::Transition {
			source,
			source_level,
			target,
			target_level,
		} => format!(
			"the transition from state {} (level {source_level}) to state {} (level {target_level}) does not move to \
			 a later level or back to level 0",
			source.index(),
			target.index()
		),
		error => error.to_string(),
	}
}
