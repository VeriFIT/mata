//! Word and run queries on a probe word: a deterministic walk from the first initial state, the same on
//! both sides (`walk` here and in `cpp/ops/word.cc`), built inside the timed region on both.

use mata_core::ops::word::EpsilonClosureOpt;
use mata_core::{EPSILON, Nfa, Run, State, Word};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, bool1, words1};

unsafe extern "C" {
	fn mcb_epsilon_closure(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_epsilon_closure_custom(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_post_walk(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_read_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_read_word_eps(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_read_word_det(aut: *const RawNfa, state: *mut u64) -> i32;
	fn mcb_is_in_lang(aut: *const RawNfa) -> i32;
	fn mcb_is_in_lang_eps(aut: *const RawNfa) -> i32;
	fn mcb_is_in_lang_prefix(aut: *const RawNfa) -> i32;
	fn mcb_get_word_for_path(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_get_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_get_shortest_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_get_shortest_accepting_run(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_get_words(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	#[cfg(mata_generator_support)]
	fn mcb_get_words_lazy(aut: *const RawNfa, len: *mut usize) -> *mut u32;
}

/// The length of the probe walk.
const WALK_LENGTH: usize = 1000;
/// The bound of `get_words`.
const MAX_LENGTH: usize = 2;
/// The number of words taken from `get_words_lazy`.
#[cfg(mata_generator_support)]
const LAZY_WORDS: usize = 1000;

/// The probe walk of `cpp/ops/word.cc`: from the first initial state over non-epsilon transitions, picking
/// the symbol post and the target by the step number.
fn walk(aut: &Nfa) -> Run {
	let mut run = Run::default();
	let Some(mut state) = aut.initial.iter().next() else {
		return run;
	};
	run.path.push(state);
	for step in 0..WALK_LENGTH {
		let post = aut.delta.state_post(state);
		let num_symbols =
			post.len() - usize::from(post.last().is_some_and(|p| p.symbol == EPSILON));
		if num_symbols == 0 {
			break;
		}
		let symbol_post = &post[(step * 7919) % num_symbols];
		if symbol_post.targets.is_empty() {
			break;
		}
		state = symbol_post.targets[step % symbol_post.targets.len()];
		run.word.push(symbol_post.symbol);
		run.path.push(state);
	}
	run
}

fn sorted_initial(aut: &Nfa) -> Vec<State> {
	let mut initial = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	initial
}

/// `[0]` for no word, `[1, symbols...]` for a word, as the glue encodes it.
fn of_optional(word: Option<Word>) -> Vec<u32> {
	match word {
		None => vec![0],
		Some(word) => std::iter::once(1).chain(word).collect(),
	}
}

/// Each word as its length followed by its symbols, as the glue encodes them.
fn of_words<'a>(words: impl IntoIterator<Item = &'a Word>) -> Vec<u32> {
	let mut out = Vec::new();
	for word in words {
		out.push(word.len() as u32);
		out.extend_from_slice(word);
	}
	out
}

fn post_walk(aut: &Nfa) -> Vec<u32> {
	let run = walk(aut);
	let mut current = sorted_initial(aut);
	let mut out = Vec::with_capacity(run.word.len());
	for &symbol in &run.word {
		current = aut.post(&current, symbol, EpsilonClosureOpt::BeforeAndAfter);
		out.push(current.len() as u32);
	}
	out.extend_from_slice(&current);
	out
}

fn shortest_accepting_run(aut: &Nfa) -> Vec<u32> {
	let distances = aut.distances_to_final();
	let Some(state) = aut
		.initial
		.iter()
		.find(|&state| distances[state as usize] != State::MAX)
	else {
		return Vec::new();
	};
	let run = aut.get_shortest_accepting_run_from_state(state, &distances);
	let mut out = vec![run.word.len() as u32];
	out.extend_from_slice(&run.word);
	out.extend_from_slice(&run.path);
	out
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = query_specs();
	specs.extend(witness_specs());
	specs.extend(lazy_specs());
	specs
}

fn query_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "epsilon_closure",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_epsilon_closure, &auts[0])),
			rust: |auts| {
				RustOut::Words(auts[0].epsilon_closure(&sorted_initial(&auts[0]), &[EPSILON]))
			},
		},
		OpSpec {
			name: "epsilon_closure_custom",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_epsilon_closure_custom, &auts[0])),
			rust: |auts| {
				RustOut::Words(auts[0].epsilon_closure(&sorted_initial(&auts[0]), &[0, 1]))
			},
		},
		OpSpec {
			name: "post_walk",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_post_walk, &auts[0])),
			rust: |auts| RustOut::Words(post_walk(&auts[0])),
		},
		OpSpec {
			name: "read_word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_read_word, &auts[0])),
			rust: |auts| RustOut::Words(auts[0].read_word(&walk(&auts[0]).word, false)),
		},
		OpSpec {
			name: "read_word_eps",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_read_word_eps, &auts[0])),
			rust: |auts| RustOut::Words(auts[0].read_word(&walk(&auts[0]).word, true)),
		},
		OpSpec {
			name: "read_word_det",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut state = 0;
				// SAFETY: the automaton is alive; the glue writes `state`.
				let status = unsafe { mcb_read_word_det(auts[0].as_ptr(), &raw mut state) };
				assert_eq!(status, 0, "libmata threw");
				CppOut::Num(state)
			},
			rust: |auts| {
				RustOut::Num(
					auts[0]
						.read_word_det(&walk(&auts[0]).word)
						.map_or(u64::MAX, u64::from),
				)
			},
		},
		OpSpec {
			name: "is_in_lang",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_in_lang, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_in_lang(&walk(&auts[0]).word, false)),
		},
		OpSpec {
			name: "is_in_lang_eps",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_in_lang_eps, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_in_lang(&walk(&auts[0]).word, true)),
		},
		OpSpec {
			name: "is_in_lang_prefix",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_in_lang_prefix, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_in_lang_prefix(&walk(&auts[0]).word, false)),
		},
	]
}

fn witness_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "get_word_for_path",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_word_for_path, &auts[0])),
			rust: |auts| {
				RustOut::Words(of_optional(auts[0].get_word_for_path(&walk(&auts[0]).path)))
			},
		},
		OpSpec {
			name: "get_word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_word, &auts[0])),
			rust: |auts| RustOut::Words(of_optional(auts[0].get_word(Some(EPSILON)))),
		},
		OpSpec {
			name: "get_shortest_word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_shortest_word, &auts[0])),
			rust: |auts| RustOut::Words(of_optional(auts[0].get_shortest_word(Some(EPSILON)))),
		},
		OpSpec {
			name: "get_shortest_accepting_run",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_shortest_accepting_run, &auts[0])),
			rust: |auts| RustOut::Words(shortest_accepting_run(&auts[0])),
		},
		OpSpec {
			name: "get_words",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_words, &auts[0])),
			rust: |auts| RustOut::Words(of_words(&auts[0].get_words(MAX_LENGTH))),
		},
	]
}

/// The `get_words_lazy` spec: Emscripten's libmata lacks `std::generator`, so the C++ side is unavailable there.
#[cfg(mata_generator_support)]
fn lazy_specs() -> Vec<OpSpec> {
	vec![OpSpec {
		name: "get_words_lazy",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| CppOut::Words(words1(mcb_get_words_lazy, &auts[0])),
		rust: |auts| {
			let words: Vec<Word> = auts[0].get_words_lazy(None).take(LAZY_WORDS).collect();
			RustOut::Words(of_words(&words))
		},
	}]
}

#[cfg(not(mata_generator_support))]
fn lazy_specs() -> Vec<OpSpec> {
	Vec::new()
}
