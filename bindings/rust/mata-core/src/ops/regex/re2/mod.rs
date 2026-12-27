//! Constructing an NFA from an RE2 regular expression (libmata's `src/re2parser.cc` and the vendored RE2).
//!
//! The port covers the whole syntax the vendored RE2 parses under libmata's options, including counted
//! repetitions, Unicode groups, named captures, all three character encodings it can reach and the byte-level
//! compilation of UTF-8. There is no approximation or separate rejection list: a pattern either compiles to
//! exactly the program libmata's RE2 builds, or the same error libmata reports is returned. The parser, its
//! simplifications, the compiler and the flattening of the program are ported because Mata numbers the states
//! after that program, so an equivalent program of a different shape would not match.
//!
//! Regex printing, which this module's parent is named for, is unrelated and lives beside this submodule.

mod charclass;
mod compile;
mod parse;
mod regexp;
mod simplify;
#[rustfmt::skip]
mod tables;

use std::fmt;

use super::super::reduce::{ReductionAlgorithm, reduce};
use super::super::residual::ReductionDirection;
use crate::{Nfa, State, Symbol};
use compile::{Inst, InstOp, Prog};
use regexp::Arena;

/// A Unicode code point (RE2's `Rune`).
type Rune = i32;
/// The largest code point, RE2's `Runemax`.
const RUNE_MAX: Rune = 0x0010_FFFF;

/// The encoding of the pattern (`Encoding`, mirroring `re2::Regexp::ParseFlags`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
	/// The pattern is UTF-8; the NFA consumes the bytes of the encoded symbols.
	Utf8,
	/// Every byte of the pattern is one symbol (the default of the C++ overloads).
	#[default]
	Latin1,
}

/// Options of the conversion and of the post-processing of the result (libmata's `Re2Options`).
#[derive(Clone, Copy, Debug)]
pub struct Re2Options {
	/// Translate every instruction of the program to a state, with an `epsilon` transition for each step that
	/// consumes no symbol. Otherwise the program is converted directly, without epsilon transitions.
	pub keep_epsilon: bool,
	/// The symbol representing epsilon transitions.
	pub epsilon: Symbol,
	/// Encoding of the pattern and of the bytes the NFA consumes.
	pub encoding: Encoding,
	/// Trim the created NFA. Without epsilon transitions only an unmatchable branch leaves useless states.
	pub trim: bool,
	/// Reduce the NFA by forward simulation reduction; costs seconds on large regexes.
	pub reduce: bool,
	/// Approximate RE2 program memory budget in bytes; non-positive values keep RE2's default of 8 MiB.
	/// It applies to compilation, not to trimming or reduction.
	pub max_mem: i64,
}

impl Default for Re2Options {
	fn default() -> Self {
		Re2Options {
			keep_epsilon: false,
			epsilon: 306,
			encoding: Encoding::Latin1,
			trim: true,
			reduce: true,
			max_mem: 0,
		}
	}
}

/// RE2's `RegexpStatusCode`, the reason it rejected a pattern.
#[allow(missing_docs)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Re2ErrorCode {
	Internal,
	BadEscape,
	BadCharClass,
	BadCharRange,
	MissingBracket,
	MissingParen,
	UnexpectedParen,
	TrailingBackslash,
	RepeatArgument,
	RepeatSize,
	RepeatOp,
	BadPerlOp,
	BadUtf8,
	BadNamedCapture,
}

impl Re2ErrorCode {
	/// RE2's message for the code.
	#[must_use]
	pub fn text(self) -> &'static str {
		match self {
			Re2ErrorCode::Internal => "unexpected error",
			Re2ErrorCode::BadEscape => "invalid escape sequence",
			Re2ErrorCode::BadCharClass => "invalid character class",
			Re2ErrorCode::BadCharRange => "invalid character class range",
			Re2ErrorCode::MissingBracket => "missing ]",
			Re2ErrorCode::MissingParen => "missing )",
			Re2ErrorCode::UnexpectedParen => "unexpected )",
			Re2ErrorCode::TrailingBackslash => "trailing \\",
			Re2ErrorCode::RepeatArgument => "no argument for repetition operator",
			Re2ErrorCode::RepeatSize => "invalid repetition size",
			Re2ErrorCode::RepeatOp => "bad repetition operator",
			Re2ErrorCode::BadPerlOp => "invalid perl operator",
			Re2ErrorCode::BadUtf8 => "invalid UTF-8",
			Re2ErrorCode::BadNamedCapture => "invalid named capture group",
		}
	}
}

/// Why a pattern could not become an NFA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Re2Error {
	/// RE2 could not parse the pattern: the code and the part of the pattern it blames.
	Parse {
		/// Why RE2 rejected the pattern.
		code: Re2ErrorCode,
		/// The offending part of the pattern; empty when there is none. For Latin-1 patterns RE2 blames the
		/// UTF-8 it converted them to, so the bytes need not be valid UTF-8.
		arg: Vec<u8>,
	},
	/// The program exceeded RE2's memory budget, or a walk over the tree ran out of visits.
	CompileBudget,
}

impl Re2Error {
	/// libmata's exception kind: both are `std::invalid_argument`.
	#[must_use]
	pub fn kind(&self) -> &'static str {
		"invalid_argument"
	}

	/// The bytes of the message libmata builds.
	#[must_use]
	pub fn message_bytes(&self, pattern: &[u8]) -> Vec<u8> {
		match self {
			Re2Error::CompileBudget => {
				b"Error compiling the regular expression: it exceeds RE2's memory budget".to_vec()
			}
			Re2Error::Parse { code, arg } => {
				let mut message = Vec::with_capacity(50 + arg.len());
				message.extend_from_slice(b"Error parsing '");
				message.extend_from_slice(pattern);
				message.extend_from_slice(b"': ");
				message.extend_from_slice(code.text().as_bytes());
				if !arg.is_empty() {
					message.extend_from_slice(b": ");
					message.extend_from_slice(arg);
				}
				message
			}
		}
	}
}

impl fmt::Display for Re2Error {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(out, "{}", String::from_utf8_lossy(&self.message_bytes(b"")))
	}
}

impl std::error::Error for Re2Error {}

/// A parsed RE2 pattern (`re2::Regexp` before simplification). Opaque; the tree is only the intermediate step.
pub struct Re2Regexp {
	arena: Arena,
	root: regexp::Id,
}

impl fmt::Debug for Re2Regexp {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		out.debug_struct("Re2Regexp").finish_non_exhaustive()
	}
}

/// `mata::parser::RegexParser::parse_regex_string`, without compiling the pattern.
///
/// # Errors
///
/// The code and the blamed part of the pattern, as RE2 reports them.
pub fn parse_re2(pattern: &[u8], encoding: Encoding) -> Result<Re2Regexp, Re2Error> {
	let mut arena = Arena::default();
	let flags = regexp::flags::CLASS_NL
		| regexp::flags::LIKE_PERL
		| match encoding {
			Encoding::Latin1 => regexp::flags::LATIN1,
			Encoding::Utf8 => 0,
		};
	let root = parse::parse(&mut arena, pattern, flags).map_err(|failure| Re2Error::Parse {
		code: failure.code,
		arg: failure.arg,
	})?;
	Ok(Re2Regexp { arena, root })
}

/// A flattened RE2 program (`re2::Prog`), the intermediate step between parsing and the NFA.
#[derive(Clone, Debug)]
pub struct Re2Program(Prog);

impl Re2Program {
	/// The number of instructions, which is the number of states of the conversion with epsilon transitions.
	#[must_use]
	pub fn size(&self) -> usize {
		self.0.inst.len()
	}

	/// `RegexParser::convert_prog_without_epsilon`: a state per instruction list the program continues at.
	#[must_use]
	pub fn to_nfa(&self) -> Nfa {
		convert_without_epsilon(&self.0)
	}

	/// `RegexParser::convert_prog_with_epsilon`: a state per instruction, epsilon transitions for the steps
	/// that consume no symbol.
	#[must_use]
	pub fn to_nfa_with_epsilon(&self, epsilon: Symbol) -> Nfa {
		convert_with_epsilon(&self.0, epsilon)
	}
}

impl Re2Regexp {
	/// `re2::Regexp::CompileToProg`: simplifies, compiles and flattens the pattern, without building an NFA.
	///
	/// # Errors
	///
	/// [`Re2Error::CompileBudget`] when the program exceeds the budget or a walk runs out of visits.
	pub fn compile(&mut self, max_mem: i64) -> Result<Re2Program, Re2Error> {
		let budget = if max_mem > 0 { max_mem } else { 8 << 20 };
		// (2 * budget) / 3, exact and without overflow; a positive caller budget of one instruction is valid.
		let scaled = budget / 3 * 2 + ((budget % 3) * 2) / 3;
		let compile_budget = if max_mem > 0 && scaled == 0 {
			1
		} else {
			scaled
		};
		match compile::compile(&mut self.arena, self.root, compile_budget) {
			Some(program) => Ok(Re2Program(program)),
			None => Err(Re2Error::CompileBudget),
		}
	}

	/// Compiles and converts the pattern, then trims and reduces the NFA as requested.
	///
	/// # Errors
	///
	/// As [`parse_re2`] and [`Re2Regexp::compile`].
	pub fn create_nfa(&mut self, options: &Re2Options) -> Result<Nfa, Re2Error> {
		let program = self.compile(options.max_mem)?;
		let mut nfa = if options.keep_epsilon {
			program.to_nfa_with_epsilon(options.epsilon)
		} else {
			program.to_nfa()
		};
		if options.trim {
			nfa.trim();
		}
		if options.reduce {
			nfa = reduce(
				&nfa,
				ReductionAlgorithm::Simulation,
				ReductionDirection::Forward,
			);
		}
		Ok(nfa)
	}
}

/// `mata::parser::create_nfa(pattern, Re2Options)`.
///
/// # Errors
///
/// When RE2 rejects the pattern or its program exceeds the memory budget.
pub fn create_nfa(pattern: &[u8], options: &Re2Options) -> Result<Nfa, Re2Error> {
	parse_re2(pattern, options.encoding)?.create_nfa(options)
}

/// `mata::nfa::builder::create_from_regex`: Latin-1, no epsilon transitions, trimmed, and reduced on request.
///
/// # Errors
///
/// As [`create_nfa`].
pub fn create_from_regex(pattern: &[u8], reduce_result: bool) -> Result<Nfa, Re2Error> {
	create_nfa(
		pattern,
		&Re2Options {
			reduce: reduce_result,
			..Re2Options::default()
		},
	)
}

/// The bytes a byte-range instruction consumes: its range, plus the upper-case variants of lower-case ASCII
/// letters when it folds case.
fn byte_range_symbols(inst: &Inst) -> Vec<Symbol> {
	let mut symbols = Vec::with_capacity(usize::from(inst.hi - inst.lo) * 2 + 2);
	for symbol in inst.lo..=inst.hi {
		symbols.push(Symbol::from(symbol));
		if inst.foldcase && symbol.is_ascii_lowercase() {
			symbols.push(Symbol::from(symbol - 32));
		}
	}
	symbols
}

fn convert_with_epsilon(prog: &Prog, epsilon: Symbol) -> Nfa {
	let size = prog.inst.len();
	let start = prog.start as State;
	let mut nfa = Nfa::with_states(size);
	nfa.initial.insert(start);
	let mut visited = vec![false; size];
	let mut worklist = vec![start];
	visited[start as usize] = true;
	while let Some(pc) = worklist.pop() {
		let inst = &prog.inst[pc as usize];
		let mut visit = |target: u32, worklist: &mut Vec<State>| {
			if !visited[target as usize] {
				visited[target as usize] = true;
				worklist.push(target as State);
			}
		};
		match inst.op {
			InstOp::Match => nfa.final_.insert(pc),
			InstOp::Fail | InstOp::AltMatch => {}
			InstOp::Nop | InstOp::Capture | InstOp::EmptyWidth => {
				nfa.add_transition(pc, epsilon, inst.out as State);
				visit(inst.out, &mut worklist);
			}
			InstOp::ByteRange => {
				for symbol in byte_range_symbols(inst) {
					nfa.add_transition(pc, symbol, inst.out as State);
				}
				visit(inst.out, &mut worklist);
			}
			InstOp::Alt => unreachable!("a flattened program has no Alt instructions"),
		}
		if !inst.last {
			nfa.add_transition(pc, epsilon, pc + 1);
			visit(pc + 1, &mut worklist);
		}
	}
	nfa
}

fn convert_without_epsilon(prog: &Prog) -> Nfa {
	let size = prog.inst.len();
	let no_state = State::MAX;
	// The state continuing at each instruction, and the instruction each state continues at.
	let mut state_of_pc = vec![no_state; size];
	let mut pc_of_state: Vec<State> = Vec::new();
	let state_continuing_at =
		|pc: u32, state_of_pc: &mut Vec<State>, pc_of_state: &mut Vec<State>| {
			let slot = &mut state_of_pc[pc as usize];
			if *slot == no_state {
				*slot = pc_of_state.len() as State;
				pc_of_state.push(pc as State);
			}
			*slot
		};
	let mut nfa = Nfa::new();
	nfa.initial.insert(state_continuing_at(
		prog.start,
		&mut state_of_pc,
		&mut pc_of_state,
	));
	let mut visited_by = vec![no_state; size];
	let mut stack: Vec<State> = Vec::new();
	let mut moves: Vec<(Symbol, State)> = Vec::new();
	let mut state = 0;
	while state < pc_of_state.len() as State {
		let mut is_final = false;
		moves.clear();
		stack.push(pc_of_state[state as usize]);
		while let Some(pc) = stack.pop() {
			if visited_by[pc as usize] == state {
				continue;
			}
			visited_by[pc as usize] = state;
			let inst = &prog.inst[pc as usize];
			if !inst.last {
				stack.push(pc + 1);
			}
			match inst.op {
				InstOp::Match => is_final = true,
				InstOp::Fail | InstOp::AltMatch => {}
				InstOp::Nop | InstOp::Capture | InstOp::EmptyWidth => stack.push(inst.out as State),
				InstOp::ByteRange => {
					let target = state_continuing_at(inst.out, &mut state_of_pc, &mut pc_of_state);
					for symbol in byte_range_symbols(inst) {
						moves.push((symbol, target));
					}
				}
				InstOp::Alt => unreachable!("a flattened program has no Alt instructions"),
			}
		}
		if is_final {
			nfa.final_.insert(state);
		}
		moves.sort_unstable();
		moves.dedup();
		let post = nfa.delta.mutable_state_post(state);
		for (symbol, target) in moves.drain(..) {
			if post.last().is_none_or(|last| last.symbol != symbol) {
				post.push(crate::SymbolPost::new(symbol));
			}
			post.last_mut()
				.expect("a symbol post")
				.targets
				.push_back(target);
		}
		state += 1;
	}
	// States without transitions that are not final still exist.
	if !pc_of_state.is_empty() {
		nfa.add_state_at(pc_of_state.len() as State - 1);
	}
	nfa
}

#[cfg(test)]
mod tests;
