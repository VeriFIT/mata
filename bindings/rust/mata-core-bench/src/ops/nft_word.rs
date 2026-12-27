use std::time::Instant;

use mata_core::nft::JumpMode;
use mata_core::ops::nft_word::{self, PostOptions};
use mata_core::ops::word::EpsilonClosureOpt;
use mata_core::{DONT_CARE, EPSILON, Level, Nft, State, Symbol, Word};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{RawNft, take_words};

unsafe extern "C" {
	fn mcb_nft_post_words(aut: *const RawNft, mode: u32, len: *mut usize) -> *mut u32;
	fn mcb_nft_post_words_variant(
		aut: *const RawNft,
		mode: u32,
		variant: u32,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nft_read_word(aut: *const RawNft, mode: u32, len: *mut usize) -> *mut u32;
	fn mcb_nft_read_flat_word(aut: *const RawNft, mode: u32, len: *mut usize) -> *mut u32;
	fn mcb_nft_is_in_lang(aut: *const RawNft, mode: u32, prefix: i32) -> i32;
	fn mcb_nft_is_in_lang_no_epsilon_cycles(aut: *const RawNft, mode: u32, prefix: i32) -> i32;
	fn mcb_nft_is_in_lang_exact(aut: *const RawNft, mode: u32) -> i32;
	fn mcb_nft_level_word_roundtrip(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_flat_word_roundtrip(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_post_symbol(aut: *const RawNft, opt: u32, len: *mut usize) -> *mut u32;
	fn mcb_nft_post_level(aut: *const RawNft, opt: u32, mode: u32, len: *mut usize) -> *mut u32;
	fn mcb_nft_get_words(
		aut: *const RawNft,
		mode: u32,
		max_length: usize,
		len: *mut usize,
	) -> *mut u32;
	#[cfg(mata_generator_support)]
	fn mcb_nft_get_words_lazy(
		aut: *const RawNft,
		mode: u32,
		max_words: usize,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nft_get_word_for_path(
		aut: *const RawNft,
		seconds: *mut f64,
		len: *mut usize,
	) -> *mut u32;
}

/// Ends each post of one result, and marks a missing word or an unsupported jump mode, as in the glue.
const MARK: u32 = u32::MAX;
/// The bound on transitions of `get_words`, which keeps the word sets small.
const MAX_TRANSITIONS: usize = 4;
/// The number of words taken from `get_words_lazy`.
#[cfg(mata_generator_support)]
const LAZY_WORDS: usize = 100;
/// The number of accepting runs read back by `get_word_for_path`.
const NUM_RUNS: usize = 64;

/// The same bounded deterministic tape words as `cpp/ops/nft-word.cc`.
fn probe_words(aut: &Nft) -> Vec<Vec<Symbol>> {
	let mut symbols = aut
		.aut
		.delta
		.posts()
		.iter()
		.flat_map(|post| post.iter().map(|symbol_post| symbol_post.symbol))
		.filter(|&symbol| symbol != EPSILON && symbol != DONT_CARE)
		.collect::<Vec<_>>();
	symbols.sort_unstable();
	symbols.dedup();
	let mut words = vec![Vec::new(); aut.levels.num_levels];
	for (level, word) in words.iter_mut().enumerate() {
		for index in 0..symbols.len().min(8) {
			word.push(symbols[(index * 5 + level * 3) % symbols.len()]);
		}
	}
	if let Some(first) = words.first_mut()
		&& !first.is_empty()
	{
		let at = first.len() / 2;
		first[at] = EPSILON;
	}
	words
}

fn mode_code(mode: JumpMode) -> u32 {
	match mode {
		JumpMode::RepeatSymbol => 0,
		JumpMode::AppendDontCares => 1,
		JumpMode::NoJump => 2,
	}
}

fn cpp_words(
	op: unsafe extern "C" fn(*const RawNft, u32, *mut usize) -> *mut u32,
	aut: &super::CppNft,
	mode: JumpMode,
) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: `aut` is alive and the glue writes the returned array length.
	let words = unsafe { op(aut.as_ptr(), mode_code(mode), &raw mut len) };
	take_words(words, len)
}

#[derive(Clone, Copy)]
enum PostVariant {
	All = 0,
	Selected = 1,
	Levels = 2,
	ArbitrarySources = 3,
	NoClosureAfter = 4,
	EarlyExit = 5,
	EarlyExitInitial = 6,
}

/// Non-initial zero-level states when there are any, sampled like the C++ glue.
fn arbitrary_sources(aut: &Nft) -> Vec<State> {
	let mut sources: Vec<State> = (0..aut.num_states() as State)
		.filter(|&state| aut.levels.get(state) == 0 && !aut.aut.initial.contains(state))
		.collect();
	if sources.is_empty() {
		sources.extend((0..aut.num_states() as State).filter(|&state| aut.levels.get(state) == 0));
	}
	if sources.is_empty() {
		return nft_word::sorted_initial(aut);
	}
	let mut sampled = vec![sources[sources.len() / 3], sources[2 * sources.len() / 3]];
	sampled.sort_unstable();
	sampled.dedup();
	sampled
}

fn post_variant(aut: &Nft, mode: JumpMode, variant: PostVariant) -> Vec<u32> {
	let words = probe_words(aut);
	let sources = if matches!(variant, PostVariant::ArbitrarySources) {
		arbitrary_sources(aut)
	} else {
		nft_word::sorted_initial(aut)
	};
	let selected: Vec<bool> = (0..words.len()).map(|level| level % 2 == 0).collect();
	let mapped: Vec<(Level, Vec<Symbol>)> = words
		.iter()
		.enumerate()
		.filter(|(level, _)| words.len() == 1 || level % 2 == 1)
		.map(|(level, word)| (level as Level, word.clone()))
		.collect();
	let options = match variant {
		PostVariant::Selected => PostOptions::Selected(&selected),
		PostVariant::Levels => PostOptions::Levels(&mapped),
		_ => PostOptions::All,
	};
	let after_input = |_: State, positions: &[usize]| positions.iter().any(|&at| at != 0);
	let at_start = |_: State, positions: &[usize]| positions.iter().all(|&at| at == 0);
	let early_exit: Option<nft_word::EarlyExit<'_>> = match variant {
		PostVariant::EarlyExit => Some(&after_input),
		PostVariant::EarlyExitInitial => Some(&at_start),
		_ => None,
	};
	let result = nft_word::post_words(
		aut,
		&sources,
		&words,
		options,
		!matches!(variant, PostVariant::NoClosureAfter),
		mode,
		early_exit,
	)
	.expect("valid probe words");
	let mut out = result.states.as_slice().to_vec();
	out.push(u32::MAX);
	out.extend_from_slice(result.visited_zero_level_states.as_slice());
	out
}

fn post(aut: &Nft, mode: JumpMode) -> Vec<u32> {
	post_variant(aut, mode, PostVariant::All)
}

fn flat_probe_word(aut: &Nft) -> Vec<Symbol> {
	let words = probe_words(aut);
	let mut flat = Vec::with_capacity(words.iter().map(Vec::len).sum());
	for index in 0..words.first().map_or(0, Vec::len) {
		for word in &words {
			flat.push(word[index]);
		}
	}
	flat
}

fn read_flat(aut: &Nft, mode: JumpMode) -> Vec<u32> {
	nft_word::read_word(aut, &flat_probe_word(aut), mode)
		.expect("interspersed probe has divisible length")
		.as_slice()
		.to_vec()
}

fn read(aut: &Nft, mode: JumpMode) -> Vec<u32> {
	nft_word::read_word_by_levels(aut, &probe_words(aut), mode)
		.expect("valid probe words")
		.as_slice()
		.to_vec()
}

fn is_in_lang(aut: &Nft, mode: JumpMode, prefix: bool) -> bool {
	nft_word::is_in_lang_by_levels(aut, &probe_words(aut), prefix, mode, true)
		.expect("valid probe words")
}

fn is_in_lang_no_epsilon_cycles(aut: &Nft, mode: JumpMode, prefix: bool) -> bool {
	nft_word::is_in_lang_by_levels(aut, &probe_words(aut), prefix, mode, false)
		.expect("valid probe words")
}

fn is_in_lang_exact(aut: &Nft, mode: JumpMode) -> bool {
	nft_word::is_in_lang(aut, &probe_words(aut), mode).expect("valid probe words")
}

fn level_word_roundtrip(aut: &Nft) -> Vec<u32> {
	let flat = (0..6 * aut.levels.num_levels as u32).collect::<Vec<_>>();
	let words = nft_word::mk_level_word_from_word(aut, &flat).expect("divisible flat probe");
	let mut out = Vec::new();
	for word in words {
		out.push(word.len() as u32);
		out.extend(word);
	}
	out
}

fn flat_word_roundtrip(aut: &Nft) -> Vec<u32> {
	nft_word::mk_word_from_level_word(aut, &probe_words(aut)).expect("valid tape count")
}

macro_rules! word_spec {
	($name:literal, $cpp_op:ident, $rust_op:ident, $mode:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_words($cpp_op, &auts[0], $mode)),
			rust: |auts| RustOut::Words($rust_op(&auts[0], $mode)),
		}
	};
}

macro_rules! membership_spec {
	($name:literal, $mode:expr, $prefix:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the input is alive; the glue only reads it.
				let value = unsafe {
					mcb_nft_is_in_lang(auts[0].as_ptr(), mode_code($mode), i32::from($prefix))
				};
				assert!(value >= 0, "libmata threw");
				CppOut::Bool(value == 1)
			},
			rust: |auts| RustOut::Bool(is_in_lang(&auts[0], $mode, $prefix)),
		}
	};
}

macro_rules! no_cycles_membership_spec {
	($name:literal, $mode:expr, $prefix:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &["skip_epsilon_cycles"],
			cpp: |auts| {
				// SAFETY: the input is alive; preparation established the fast-path contract.
				let value = unsafe {
					mcb_nft_is_in_lang_no_epsilon_cycles(
						auts[0].as_ptr(),
						mode_code($mode),
						i32::from($prefix),
					)
				};
				assert!(value >= 0, "libmata threw");
				CppOut::Bool(value == 1)
			},
			rust: |auts| RustOut::Bool(is_in_lang_no_epsilon_cycles(&auts[0], $mode, $prefix)),
		}
	};
}

macro_rules! exact_membership_spec {
	($name:literal, $mode:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the input is alive; the glue only reads it.
				let value = unsafe { mcb_nft_is_in_lang_exact(auts[0].as_ptr(), mode_code($mode)) };
				assert!(value >= 0, "libmata threw");
				CppOut::Bool(value == 1)
			},
			rust: |auts| RustOut::Bool(is_in_lang_exact(&auts[0], $mode)),
		}
	};
}

macro_rules! post_variant_spec {
	($name:literal, $variant:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue writes the returned array length.
				let words = unsafe {
					mcb_nft_post_words_variant(
						auts[0].as_ptr(),
						mode_code(JumpMode::RepeatSymbol),
						$variant as u32,
						&raw mut len,
					)
				};
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(post_variant(&auts[0], JumpMode::RepeatSymbol, $variant)),
		}
	};
}

fn opt_code(opt: EpsilonClosureOpt) -> u32 {
	match opt {
		EpsilonClosureOpt::None => 0,
		EpsilonClosureOpt::Before => 1,
		EpsilonClosureOpt::After => 2,
		EpsilonClosureOpt::BeforeAndAfter => 3,
	}
}

/// The least symbol other than EPSILON on a transition from an initial state, or EPSILON, as in the glue.
fn initial_symbol(aut: &Nft) -> Symbol {
	let mut least = EPSILON;
	for state in &aut.aut.initial {
		if let Some(symbol_post) = aut
			.aut
			.delta
			.state_post(state)
			.iter()
			.find(|symbol_post| symbol_post.symbol != EPSILON)
		{
			least = least.min(symbol_post.symbol);
		}
	}
	least
}

fn post_symbol(aut: &Nft, opt: EpsilonClosureOpt) -> Vec<u32> {
	let initial = nft_word::sorted_initial(aut);
	let mut out = Vec::new();
	for symbol in [initial_symbol(aut), EPSILON, DONT_CARE] {
		out.extend(aut.post(&initial, symbol, opt));
		out.push(MARK);
	}
	out
}

fn post_level(aut: &Nft, opt: EpsilonClosureOpt, mode: JumpMode) -> Vec<u32> {
	let initial = nft_word::sorted_initial(aut);
	let symbol = initial_symbol(aut);
	let last = (aut.levels.num_levels - 1) as Level;
	let mut out = Vec::new();
	for (probe, level) in [(symbol, 0), (symbol, last), (EPSILON, 0), (DONT_CARE, last)] {
		out.extend(aut.post_at_level(&initial, probe, level, opt, mode));
		out.push(MARK);
	}
	out
}

fn append_word(out: &mut Vec<u32>, word: &[Symbol]) {
	out.push(word.len() as u32);
	out.extend_from_slice(word);
}

fn get_words(aut: &Nft, mode: JumpMode) -> Vec<u32> {
	let mut out = Vec::new();
	match aut.get_words(Some(MAX_TRANSITIONS), mode) {
		Ok(words) => words.iter().for_each(|word| append_word(&mut out, word)),
		Err(_) => out.push(MARK),
	}
	out
}

#[cfg(mata_generator_support)]
fn get_words_lazy(aut: &Nft, mode: JumpMode) -> Vec<u32> {
	let mut out = Vec::new();
	for word in aut.get_words_lazy(None, mode).take(LAZY_WORDS) {
		match word {
			Ok(word) => append_word(&mut out, &word),
			Err(_) => out.push(MARK),
		}
	}
	out
}

/// The accepting runs of the glue's `accepting_runs`: through up to [`NUM_RUNS`] states spread evenly over
/// the breadth-first order from the initial states, among those reaching a final state.
fn accepting_runs(aut: &Nft) -> Vec<Vec<State>> {
	let num_states = aut.num_states();
	let distances = aut.aut.distances_to_final();
	let mut parent = vec![State::MAX; num_states];
	let mut seen = vec![false; num_states];
	let mut order = nft_word::sorted_initial(aut);
	for &state in &order {
		seen[state as usize] = true;
	}
	let mut head = 0;
	while let Some(&state) = order.get(head) {
		head += 1;
		for symbol_post in aut.aut.delta.state_post(state).iter() {
			for &target in &symbol_post.targets {
				if !seen[target as usize] {
					seen[target as usize] = true;
					parent[target as usize] = state;
					order.push(target);
				}
			}
		}
	}
	let candidates: Vec<State> = order
		.into_iter()
		.filter(|&state| distances[state as usize] != State::MAX)
		.collect();
	let count = NUM_RUNS.min(candidates.len());
	(0..count)
		.map(|index| {
			let state = candidates[index * candidates.len() / count];
			let mut path = Vec::new();
			let mut on_path = state;
			while on_path != State::MAX {
				path.push(on_path);
				on_path = parent[on_path as usize];
			}
			path.reverse();
			let suffix = aut
				.aut
				.get_shortest_accepting_run_from_state(state, &distances);
			path.extend_from_slice(&suffix.path[1..]);
			path
		})
		.collect()
}

/// The words of the accepting runs, timed without finding the runs.
fn word_for_path(aut: &Nft) -> (f64, Vec<u32>) {
	let runs = accepting_runs(aut);
	let mut words: Vec<Option<Word>> = Vec::with_capacity(runs.len());
	let start = Instant::now();
	for path in &runs {
		words.push(aut.get_word_for_path(path));
	}
	let seconds = start.elapsed().as_secs_f64();
	let mut out = Vec::new();
	for word in &words {
		match word {
			Some(word) => append_word(&mut out, word),
			None => out.push(MARK),
		}
	}
	(seconds, out)
}

macro_rules! post_symbol_spec {
	($name:literal, $opt:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let (opt, mut len) = (opt_code($opt), 0);
				// SAFETY: the input is alive; the glue writes the returned array length.
				let words = unsafe { mcb_nft_post_symbol(auts[0].as_ptr(), opt, &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(post_symbol(&auts[0], $opt)),
		}
	};
}

macro_rules! post_level_spec {
	($name:literal, $opt:expr, $mode:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive; the glue writes the returned array length.
				let words = unsafe {
					mcb_nft_post_level(
						auts[0].as_ptr(),
						opt_code($opt),
						mode_code($mode),
						&raw mut len,
					)
				};
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(post_level(&auts[0], $opt, $mode)),
		}
	};
}

macro_rules! words_spec {
	($name:literal, $cpp_op:ident, $bound:expr, $rust_op:ident, $mode:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let (mode, mut len) = (mode_code($mode), 0);
				// SAFETY: the input is alive; the glue writes the returned array length.
				let words = unsafe { $cpp_op(auts[0].as_ptr(), mode, $bound, &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words($rust_op(&auts[0], $mode)),
		}
	};
}

/// Tuple-word posts and reads.
fn tuple_post_specs() -> Vec<NftSpec> {
	vec![
		word_spec!(
			"nft_post_words",
			mcb_nft_post_words,
			post,
			JumpMode::RepeatSymbol
		),
		word_spec!(
			"nft_post_words_append",
			mcb_nft_post_words,
			post,
			JumpMode::AppendDontCares
		),
		word_spec!(
			"nft_post_words_no_jump",
			mcb_nft_post_words,
			post,
			JumpMode::NoJump
		),
		post_variant_spec!("nft_post_words_selected", PostVariant::Selected),
		post_variant_spec!("nft_post_words_levels", PostVariant::Levels),
		post_variant_spec!(
			"nft_post_words_arbitrary_sources",
			PostVariant::ArbitrarySources
		),
		post_variant_spec!(
			"nft_post_words_no_closure_after",
			PostVariant::NoClosureAfter
		),
		post_variant_spec!("nft_post_words_early_exit", PostVariant::EarlyExit),
		post_variant_spec!(
			"nft_post_words_early_exit_initial",
			PostVariant::EarlyExitInitial
		),
		word_spec!(
			"nft_read_word",
			mcb_nft_read_word,
			read,
			JumpMode::RepeatSymbol
		),
		word_spec!(
			"nft_read_word_append",
			mcb_nft_read_word,
			read,
			JumpMode::AppendDontCares
		),
		word_spec!(
			"nft_read_word_no_jump",
			mcb_nft_read_word,
			read,
			JumpMode::NoJump
		),
		word_spec!(
			"nft_read_flat_word",
			mcb_nft_read_flat_word,
			read_flat,
			JumpMode::RepeatSymbol
		),
		word_spec!(
			"nft_read_flat_word_append",
			mcb_nft_read_flat_word,
			read_flat,
			JumpMode::AppendDontCares
		),
		word_spec!(
			"nft_read_flat_word_no_jump",
			mcb_nft_read_flat_word,
			read_flat,
			JumpMode::NoJump
		),
	]
}

/// Membership and level-word conversions.
fn membership_specs() -> Vec<NftSpec> {
	vec![
		membership_spec!("nft_is_in_lang", JumpMode::RepeatSymbol, false),
		membership_spec!("nft_is_in_lang_append", JumpMode::AppendDontCares, false),
		membership_spec!("nft_is_in_lang_no_jump", JumpMode::NoJump, false),
		membership_spec!("nft_is_in_lang_prefix", JumpMode::RepeatSymbol, true),
		membership_spec!(
			"nft_is_in_lang_prefix_append",
			JumpMode::AppendDontCares,
			true
		),
		no_cycles_membership_spec!(
			"nft_is_in_lang_no_epsilon_cycles",
			JumpMode::RepeatSymbol,
			false
		),
		no_cycles_membership_spec!(
			"nft_is_in_lang_no_epsilon_cycles_no_jump",
			JumpMode::NoJump,
			false
		),
		no_cycles_membership_spec!(
			"nft_is_in_lang_no_epsilon_cycles_prefix",
			JumpMode::RepeatSymbol,
			true
		),
		exact_membership_spec!("nft_is_in_lang_wrapper", JumpMode::RepeatSymbol),
		exact_membership_spec!("nft_is_in_lang_wrapper_append", JumpMode::AppendDontCares),
		exact_membership_spec!("nft_is_in_lang_wrapper_no_jump", JumpMode::NoJump),
		NftSpec {
			name: "nft_level_word_roundtrip",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive; the glue writes the returned array length.
				let words = unsafe { mcb_nft_level_word_roundtrip(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(level_word_roundtrip(&auts[0])),
		},
		NftSpec {
			name: "nft_flat_word_roundtrip",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive; the glue writes the returned array length.
				let words = unsafe { mcb_nft_flat_word_roundtrip(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(flat_word_roundtrip(&auts[0])),
		},
	]
}

fn tuple_word_specs() -> Vec<NftSpec> {
	[tuple_post_specs(), membership_specs()].concat()
}

/// The words of accepting runs.
fn run_specs() -> Vec<NftSpec> {
	vec![NftSpec {
		// Timed over the words of up to 64 accepting runs, without finding the runs.
		name: "nft_get_word_for_path",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| {
			let (mut seconds, mut len) = (0.0, 0);
			// SAFETY: the input is alive; the glue writes the time and the returned array length.
			let words = unsafe {
				mcb_nft_get_word_for_path(auts[0].as_ptr(), &raw mut seconds, &raw mut len)
			};
			CppOut::TimedWords(seconds, take_words(words, len))
		},
		rust: |auts| {
			let (seconds, words) = word_for_path(&auts[0]);
			RustOut::TimedWords(seconds, words)
		},
	}]
}

/// The single-symbol posts, over all symbols and on a level.
fn post_specs() -> Vec<NftSpec> {
	vec![
		post_symbol_spec!("nft_post_symbol", EpsilonClosureOpt::None),
		post_symbol_spec!("nft_post_symbol_before", EpsilonClosureOpt::Before),
		post_symbol_spec!("nft_post_symbol_after", EpsilonClosureOpt::After),
		post_symbol_spec!(
			"nft_post_symbol_before_and_after",
			EpsilonClosureOpt::BeforeAndAfter
		),
		post_level_spec!(
			"nft_post_level",
			EpsilonClosureOpt::None,
			JumpMode::RepeatSymbol
		),
		post_level_spec!(
			"nft_post_level_before",
			EpsilonClosureOpt::Before,
			JumpMode::RepeatSymbol
		),
		post_level_spec!(
			"nft_post_level_after",
			EpsilonClosureOpt::After,
			JumpMode::RepeatSymbol
		),
		post_level_spec!(
			"nft_post_level_before_and_after",
			EpsilonClosureOpt::BeforeAndAfter,
			JumpMode::RepeatSymbol
		),
		post_level_spec!(
			"nft_post_level_append",
			EpsilonClosureOpt::None,
			JumpMode::AppendDontCares
		),
		post_level_spec!(
			"nft_post_level_before_append",
			EpsilonClosureOpt::Before,
			JumpMode::AppendDontCares
		),
		post_level_spec!(
			"nft_post_level_after_append",
			EpsilonClosureOpt::After,
			JumpMode::AppendDontCares
		),
		post_level_spec!(
			"nft_post_level_before_and_after_append",
			EpsilonClosureOpt::BeforeAndAfter,
			JumpMode::AppendDontCares
		),
		post_level_spec!(
			"nft_post_level_no_jump",
			EpsilonClosureOpt::None,
			JumpMode::NoJump
		),
		post_level_spec!(
			"nft_post_level_before_no_jump",
			EpsilonClosureOpt::Before,
			JumpMode::NoJump
		),
		post_level_spec!(
			"nft_post_level_after_no_jump",
			EpsilonClosureOpt::After,
			JumpMode::NoJump
		),
		post_level_spec!(
			"nft_post_level_before_and_after_no_jump",
			EpsilonClosureOpt::BeforeAndAfter,
			JumpMode::NoJump
		),
	]
}

/// Word enumeration.
fn enumeration_specs() -> Vec<NftSpec> {
	vec![
		words_spec!(
			"nft_get_words",
			mcb_nft_get_words,
			MAX_TRANSITIONS,
			get_words,
			JumpMode::RepeatSymbol
		),
		words_spec!(
			"nft_get_words_append",
			mcb_nft_get_words,
			MAX_TRANSITIONS,
			get_words,
			JumpMode::AppendDontCares
		),
		words_spec!(
			"nft_get_words_no_jump",
			mcb_nft_get_words,
			MAX_TRANSITIONS,
			get_words,
			JumpMode::NoJump
		),
	]
}

/// The lazy word-enumeration specs: Emscripten's libmata lacks `std::generator`, so the C++ side is unavailable there.
#[cfg(mata_generator_support)]
fn lazy_specs() -> Vec<NftSpec> {
	vec![
		words_spec!(
			"nft_get_words_lazy",
			mcb_nft_get_words_lazy,
			LAZY_WORDS,
			get_words_lazy,
			JumpMode::RepeatSymbol
		),
		words_spec!(
			"nft_get_words_lazy_append",
			mcb_nft_get_words_lazy,
			LAZY_WORDS,
			get_words_lazy,
			JumpMode::AppendDontCares
		),
		words_spec!(
			"nft_get_words_lazy_no_jump",
			mcb_nft_get_words_lazy,
			LAZY_WORDS,
			get_words_lazy,
			JumpMode::NoJump
		),
	]
}

#[cfg(not(mata_generator_support))]
fn lazy_specs() -> Vec<NftSpec> {
	Vec::new()
}

pub(super) fn specs() -> Vec<NftSpec> {
	let mut specs = tuple_word_specs();
	specs.extend(run_specs());
	specs.extend(post_specs());
	specs.extend(enumeration_specs());
	specs.extend(lazy_specs());
	specs
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::check_nft_fixture;

	/// The probe is (7, EPSILON) on tape 0 and (8, 7) on tape 1. It reaches state 4, then closes to 6.
	fn acyclic_fixture() -> Nft {
		let mut aut = Nft::with_states(7, 2);
		aut.levels.set(1, 1);
		aut.levels.set(3, 1);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(6);
		for (source, symbol, target) in [
			(0, 7, 1),
			(1, 8, 2),
			(2, EPSILON, 3),
			(3, 7, 4),
			(4, EPSILON, 5),
			(5, EPSILON, 6),
		] {
			aut.aut.add_transition(source, symbol, target);
		}
		aut
	}

	fn check(aut: &Nft, names: &[&str]) {
		let specs = specs();
		for name in names {
			let spec = specs
				.iter()
				.find(|spec| spec.name == *name)
				.unwrap_or_else(|| panic!("missing spec {name}"));
			check_nft_fixture(*spec, aut);
		}
	}

	#[test]
	fn closure_after_disabled_has_an_empty_word_fixture() {
		let mut aut = Nft::with_states(2, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(1);
		aut.aut.add_transition(0, EPSILON, 1);
		assert_ne!(
			post(&aut, JumpMode::RepeatSymbol),
			post_variant(&aut, JumpMode::RepeatSymbol, PostVariant::NoClosureAfter)
		);
		check(&aut, &["nft_post_words", "nft_post_words_no_closure_after"]);
	}

	#[test]
	fn post_options_and_early_exit_have_an_explicit_fixture() {
		let aut = acyclic_fixture();
		assert_ne!(
			post(&aut, JumpMode::RepeatSymbol),
			post_variant(&aut, JumpMode::RepeatSymbol, PostVariant::EarlyExit)
		);
		assert_eq!(arbitrary_sources(&aut), [4, 5]);
		check(
			&aut,
			&[
				"nft_post_words",
				"nft_post_words_selected",
				"nft_post_words_levels",
				"nft_post_words_arbitrary_sources",
				"nft_post_words_no_closure_after",
				"nft_post_words_early_exit",
				"nft_post_words_early_exit_initial",
			],
		);
	}

	#[test]
	fn acyclic_membership_and_flat_read_have_an_explicit_fixture() {
		let aut = acyclic_fixture();
		assert!(is_in_lang_no_epsilon_cycles(
			&aut,
			JumpMode::RepeatSymbol,
			false
		));
		assert_eq!(read_flat(&aut, JumpMode::RepeatSymbol), [4, 5, 6]);
		check(
			&aut,
			&[
				"nft_is_in_lang_no_epsilon_cycles",
				"nft_is_in_lang_no_epsilon_cycles_no_jump",
				"nft_is_in_lang_no_epsilon_cycles_prefix",
				"nft_is_in_lang_wrapper",
				"nft_is_in_lang_wrapper_append",
				"nft_is_in_lang_wrapper_no_jump",
				"nft_read_flat_word",
				"nft_read_flat_word_append",
				"nft_read_flat_word_no_jump",
			],
		);
	}
}
