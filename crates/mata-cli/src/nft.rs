// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! The `nft:` operations that take more than one call of the library.
//!
//! The transducers of a script have no jumps, so every result is unwound.
use std::iter;

use mata::nfa::DotOptions;
use mata::nft::{Composition, DontCare, EpsilonPairing, JumpMode, ProductOptions, TapeWords};
use mata::{Alphabet, Automaton, Level, Levels, Limits, Nfa, Nft, State, Symbol, Word};

use crate::nfa::{check_power, without_epsilon};

/// The most levels that a transducer of a script can have.
pub(crate) const MAX_LEVELS: usize = 1024;

pub(crate) fn check_num_levels(num_levels: usize) -> Result<(), String> {
	if (1..=MAX_LEVELS).contains(&num_levels) {
		Ok(())
	} else {
		Err(format!(
			"a transducer needs 1 to {MAX_LEVELS} levels, not {num_levels}"
		))
	}
}

fn check_same_levels(expected: usize, found: usize) -> Result<(), String> {
	if expected == found {
		Ok(())
	} else {
		Err(format!("expected {expected} levels, found {found}"))
	}
}

/// The given numbers as levels of `nft`, if they are some in increasing order.
fn levels_of(nft: &Nft, numbers: &[usize]) -> Result<Vec<Level>, String> {
	let num_levels = nft.levels().num_levels();

	if let Some(level) = numbers.iter().find(|&&level| level >= num_levels) {
		return Err(format!(
			"level {level} does not exist (the transducer has {num_levels} levels)"
		));
	}

	if !numbers.is_sorted_by(|left, right| left < right) {
		return Err("the levels are not in strictly increasing order".into());
	}

	Ok(numbers.iter().copied().map(Level::from_index).collect())
}

fn no_level_left() -> String {
	"the result would have no level".into()
}

fn to_text(error: impl std::fmt::Display) -> String {
	error.to_string()
}

pub(crate) fn to_mata(nft: &Nft, alphabet: &Alphabet) -> String {
	let mut text = String::new();
	nft.write_mata(alphabet, &mut text)
		.expect("an alphabet names every symbol, and writing to a String cannot fail");

	text
}

pub(crate) fn to_dot(nft: &Nft, alphabet: &Alphabet) -> String {
	let mut text = String::new();
	nft.write_dot(alphabet, DotOptions::default(), &mut text)
		.expect("an alphabet names every symbol, and writing to a String cannot fail");

	text
}

pub(crate) fn unwound(mut nft: Nft) -> Nft {
	if nft.has_jumps() {
		nft.unwind_jumps(DontCare::Keep);
	}

	nft
}

/// A transducer with the states of `automaton`, all of them on level 0.
pub(crate) fn on_level_zero(automaton: Nfa, num_levels: usize) -> Result<Nft, String> {
	check_num_levels(num_levels)?;
	let levels = Levels::new(
		num_levels,
		iter::repeat_n(Level::ZERO, automaton.num_states()),
	);

	Nft::new(automaton, levels).map_err(to_text)
}

/// A transducer without states.
pub(crate) fn empty(num_levels: usize) -> Result<Nft, String> {
	on_level_zero(Nfa::new(), num_levels)
}

pub(crate) fn empty_word(num_levels: usize) -> Result<Nft, String> {
	check_num_levels(num_levels)?;
	Nft::empty_word(num_levels).map_err(to_text)
}

/// The transducer of all tuples of words of one length.
pub(crate) fn sigma_star(num_levels: usize) -> Result<Nft, String> {
	on_level_zero(Automaton::universal([Symbol::DONT_CARE]), num_levels).map(unwound)
}

/// The transducer with one level that accepts `word`.
pub(crate) fn from_word(word: &[Symbol]) -> Result<Nft, String> {
	let word = word
		.iter()
		.copied()
		.filter(|symbol| !symbol.is_epsilon())
		.collect::<Word>();

	if word.is_empty() {
		return empty_word(1);
	}

	let [first, last] = [0, 1].map(State::from);
	let mut nfa = Nfa::with_states(2);
	nfa.initial.insert(first);
	nfa.finals.insert(last);
	nfa.insert_word(first, word, last).map_err(to_text)?;

	on_level_zero(nfa, 1)
}

/// The transducer that reads each word of `nfa` from all levels at once.
pub(crate) fn from_nfa(nfa: &Nfa, num_levels: usize) -> Result<Nft, String> {
	check_num_levels(num_levels)?;

	Nft::from_nfa_as(nfa, num_levels, None, JumpMode::NoJump, &Limits::NONE)
		.map(unwound)
		.map_err(to_text)
}

pub(crate) fn from_interleaved(nfa: &Nfa, num_levels: usize) -> Result<Nft, String> {
	check_num_levels(num_levels)?;

	Nft::from_interleaved(nfa.clone(), num_levels)
		.map(unwound)
		.map_err(|_| "the automaton does not encode a transducer with that many levels".into())
}

/// The sorted symbols of both transducers but epsilon and `DONT_CARE`, and the least symbol that neither has.
fn letters_of(lhs: &Nft, rhs: &Nft) -> (Vec<Symbol>, Symbol) {
	let mut letters = [lhs, rhs]
		.map(|nft| nft.automaton().used_symbols())
		.concat();

	letters.sort_unstable();
	letters.dedup();
	letters.retain(|&symbol| symbol != Symbol::EPSILON && symbol != Symbol::DONT_CARE);

	let unused = letters.iter().fold(0, |unused, letter| {
		unused + u32::from(letter.value() == unused)
	});

	(letters, Symbol::new(unused))
}

fn uses(nft: &Nft, symbol: Symbol) -> bool {
	nft.automaton()
		.used_symbols()
		.binary_search(&symbol)
		.is_ok()
}

fn has_epsilon(nft: &Nft) -> bool {
	uses(nft, Symbol::EPSILON)
}

pub(crate) fn union(lhs: &Nft, rhs: &Nft) -> Result<Nft, String> {
	check_same_levels(lhs.levels().num_levels(), rhs.levels().num_levels())?;
	lhs.union(rhs).map(unwound).map_err(to_text)
}

pub(crate) fn intersection(lhs: &Nft, rhs: &Nft) -> Result<Nft, String> {
	check_same_levels(lhs.levels().num_levels(), rhs.levels().num_levels())?;
	let options = ProductOptions {
		epsilon: EpsilonPairing::OwnOrNone,
		..ProductOptions::default()
	};

	let intersect = |lhs: &Nft, rhs: &Nft| {
		lhs.intersection_with(rhs, options)
			.map(|product| unwound(product.automaton))
			.map_err(to_text)
	};

	if ![lhs, rhs].iter().any(|nft| uses(nft, Symbol::DONT_CARE)) {
		return intersect(lhs, rhs);
	}

	// `DONT_CARE` is spelled out, with one symbol for all that the transducers do not use.
	let (mut letters, other) = letters_of(lhs, rhs);
	letters.push(other);
	letters.sort_unstable();
	let [lhs, rhs] = [lhs, rhs].map(|nft| {
		let mut nft = nft.clone();
		nft.unwind_jumps(DontCare::Replace(&letters));

		nft
	});

	let (mut automaton, levels) = intersect(&lhs, &rhs)?.into_parts();
	let others = automaton
		.delta
		.transitions()
		.filter(|transition| transition.symbol == other)
		.collect::<Vec<_>>();

	for transition in others {
		automaton
			.delta
			.remove(transition.source, other, transition.target);

		automaton
			.delta
			.insert(transition.source, Symbol::DONT_CARE, transition.target);
	}

	Nft::new(automaton, levels).map_err(to_text)
}

pub(crate) fn concat(lhs: &Nft, rhs: &Nft) -> Result<Nft, String> {
	let num_levels = lhs.levels().num_levels();
	check_same_levels(num_levels, rhs.levels().num_levels())?;
	let has_no_ends =
		|nft: &Nft| nft.automaton().initial.is_empty() || nft.automaton().finals.is_empty();
	if has_no_ends(lhs) || has_no_ends(rhs) {
		return empty(num_levels);
	}

	if ![lhs, rhs]
		.iter()
		.any(|nft| nft.can_read_only(Symbol::EPSILON))
	{
		return lhs.concat(rhs).map(unwound).map_err(to_text);
	}

	let mut concat = lhs.concat_over(rhs, Symbol::EPSILON).map_err(to_text)?;
	concat.remove_epsilon(Symbol::EPSILON);

	Ok(unwound(concat))
}

pub(crate) fn power(nft: &Nft, exponent: u32) -> Result<Nft, String> {
	check_power(nft.num_states(), exponent)?;
	Ok(unwound(nft.clone().power(exponent)))
}

/// The composition of the last level of `lhs` with the first one of `rhs`.
pub(crate) fn compose(lhs: &Nft, rhs: &Nft) -> Result<Nft, String> {
	let num_levels = lhs.levels().num_levels() + rhs.levels().num_levels() - 2;
	if num_levels == 0 {
		return Err(no_level_left());
	}

	check_num_levels(num_levels)?;
	let [mut lhs, mut rhs] = [lhs, rhs].map(Nft::clone);
	lhs.trim();
	rhs.trim();

	let level = Level::from_index(lhs.levels().num_levels() - 1);
	let mut composition = lhs
		.read_as(JumpMode::NoJump)
		.compose_on_level(
			&rhs,
			Composition::new(&[level], &[Level::ZERO]),
			&Limits::NONE,
		)
		.map_err(to_text)?;

	composition.trim();

	Ok(unwound(composition))
}

/// The transducer for what `nft` relates the words of `nfa` on its first level to, on the other levels.
pub(crate) fn apply(nft: &Nft, nfa: &Nfa) -> Result<Nft, String> {
	let language = on_level_zero(without_epsilon(nfa).into_owned(), 1)?;
	compose(&language, nft)
}

pub(crate) fn project_out(nft: &Nft, levels: &[usize]) -> Result<Nft, String> {
	let levels = levels_of(nft, levels)?;
	if levels.len() == nft.levels().num_levels() {
		return Err(no_level_left());
	}

	if levels.is_empty() {
		return Ok(nft.clone());
	}

	nft.project_out(&levels).map(unwound).map_err(to_text)
}

pub(crate) fn project_to(nft: &Nft, levels: &[usize]) -> Result<Nft, String> {
	let levels = levels_of(nft, levels)?;
	if levels.is_empty() {
		return Err(no_level_left());
	}

	nft.project_to(&levels).map(unwound).map_err(to_text)
}

pub(crate) fn insert_level(nft: &Nft, level: usize) -> Result<Nft, String> {
	check_num_levels(nft.levels().num_levels().max(level).saturating_add(1))?;

	nft.with_inserted_level(Level::from_index(level))
		.map(unwound)
		.map_err(to_text)
}

/// `mask` says for each level of the result whether it is a new one.
pub(crate) fn insert_levels(nft: &Nft, mask: &[bool]) -> Result<Nft, String> {
	let num_kept = mask.iter().filter(|&&is_new| !is_new).count();
	check_same_levels(nft.levels().num_levels(), num_kept)?;
	check_num_levels(mask.len())?;

	let new_levels = Level::all(mask.len())
		.filter(|level| mask[level.index()])
		.collect::<Vec<_>>();

	nft.with_inserted_levels(&new_levels)
		.map(unwound)
		.map_err(to_text)
}

/// `nft`, with an initial state that accepts nothing if it has none.
fn with_initial(nft: Nft) -> Result<Nft, String> {
	if !nft.automaton().initial.is_empty() {
		return Ok(nft);
	}

	let mut nft = nft;
	let state = nft.add_state(Level::ZERO).map_err(to_text)?;
	nft.insert_initial(state).map_err(to_text)?;

	Ok(nft)
}

pub(crate) fn determinize(nft: &Nft) -> Result<Nft, String> {
	with_initial(nft.determinize()).map(unwound)
}

pub(crate) fn remove_epsilon(nft: &Nft) -> Nft {
	let mut nft = nft.clone();
	nft.remove_epsilon(Symbol::EPSILON);
	nft.trim();

	unwound(nft)
}

pub(crate) fn complement(nft: &Nft, symbols: &[Symbol]) -> Result<Nft, String> {
	if has_epsilon(nft) {
		return Err("the operation needs a transducer without epsilon transitions".into());
	}

	let uses_dont_care = uses(nft, Symbol::DONT_CARE);
	if !uses_dont_care && !nft.automaton().initial.is_empty() {
		return Ok(unwound(nft.complement(symbols)));
	}

	let mut nft = with_initial(nft.clone())?;
	if uses_dont_care {
		nft.unwind_jumps(DontCare::Replace(symbols));
	}

	Ok(unwound(nft.complement(symbols)))
}

pub(crate) fn is_complete(nft: &Nft, symbols: &[Symbol]) -> Result<bool, String> {
	if symbols.contains(&Symbol::DONT_CARE) {
		return Err("DONT_CARE is not a letter of an alphabet".into());
	}

	nft.is_complete(symbols)
		.map_err(|_| "the transducer reads a symbol outside the alphabet".into())
}

pub(crate) fn is_universal(nft: &Nft, symbols: &[Symbol]) -> bool {
	if !has_epsilon(nft) {
		return nft.is_universal(symbols);
	}

	let mut nft = nft.clone();
	nft.remove_epsilon(Symbol::EPSILON);

	nft.is_universal(symbols)
}

pub(crate) fn is_included_in(lhs: &Nft, rhs: &Nft) -> Result<bool, String> {
	check_same_levels(lhs.levels().num_levels(), rhs.levels().num_levels())?;
	lhs.is_included_in(rhs).map_err(to_text)
}

pub(crate) fn is_equivalent_to(lhs: &Nft, rhs: &Nft) -> Result<bool, String> {
	check_same_levels(lhs.levels().num_levels(), rhs.levels().num_levels())?;
	lhs.is_equivalent_to(rhs).map_err(to_text)
}

pub(crate) fn is_identical(lhs: &Nft, rhs: &Nft) -> bool {
	lhs.num_states() == rhs.num_states() && lhs.is_identical(rhs)
}

/// Whether `nft` accepts one word on each level. Epsilon in a word reads nothing.
pub(crate) fn accepts(nft: &Nft, words: &[Word]) -> bool {
	nft.accepts(
		words
			.iter()
			.map(|word| word.iter().filter(|symbol| !symbol.is_epsilon())),
	)
}

/// Whether `nft` accepts the words that take turns in `word`, or prefixes of them that end at one length.
pub(crate) fn accepts_interleaved(
	nft: &Nft,
	word: &[Symbol],
	match_prefix: bool,
	has_epsilon_cycles: bool,
) -> Result<bool, String> {
	let num_levels = nft.levels().num_levels();
	let words = nft.split_word(word).ok_or_else(|| {
		format!(
			"a word of {} symbols does not interleave {num_levels} levels",
			word.len()
		)
	})?;

	if !has_epsilon_cycles && nft.has_epsilon_cycle() {
		return Err("the transducer has a cycle of epsilon transitions".into());
	}

	let mut words = words.iter().collect::<TapeWords<'_>>();
	if match_prefix {
		words = words.any_prefixes();
	}

	Ok(nft.accepts_with(&words))
}

pub(crate) fn find_words_of_lengths(
	nft: &Nft,
	lengths: &[usize],
) -> Result<Option<Vec<Word>>, String> {
	check_same_levels(nft.levels().num_levels(), lengths.len())?;
	let too_long = || "the word lengths span too many configurations".to_owned();
	if lengths.iter().any(|&length| u32::try_from(length).is_err()) {
		return Err(too_long());
	}

	nft.find_words_of_lengths(lengths).map_err(|_| too_long())
}
