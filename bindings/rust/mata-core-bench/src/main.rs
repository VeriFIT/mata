//! Checks and times the operations of `mata-core` against libmata.
//!
//! ```text
//! mata-core-bench list
//! mata-core-bench prep OUT.grp FILE.mata...
//! mata-core-bench run OP GROUP.grp [--member K] [--budget SECONDS] [--max-reps N] [--check-only] [--control]
//!     [--dump PREFIX]
//! ```
//!
//! `prep` loads .mata files over one alphabet, mintermized together, into a flat group file. `run` runs the
//! operation `OP` on the member `K` of the group (on its first automata, for an operation of more inputs),
//! with libmata and with mata-core, checks that both give the same result, and times both alternately,
//! repeating the runs for about `SECONDS` per side. It prints one JSON object; `scripts/bench.py` runs it
//! over a corpus.

// Counts of states, words, and runs fit 32 bits, as libmata's states do.
#![allow(clippy::cast_possible_truncation)]

mod cpp;
mod ops;
mod parser;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use mata_core::{JumpMode, Nfa, Nft, flat};
use serde_json::{Value, json};

use crate::cpp::{CppNfa, CppNft, Prepared};
use crate::ops::{AnySpec, CppOut, REQUIRE_EQUAL_LEVELS, RustOut, Spec};

/// A result in a comparable form.
#[derive(Debug)]
enum Canon {
	/// The flat encoding, with the initial and final states sorted.
	Nfa(Vec<u32>),
	/// A bounded construction did not fit its limits.
	NoNfa,
	/// The canonical automaton and its state maps.
	NfaWithMap(Vec<u32>, Vec<u32>),
	/// The flat transducer encoding, with the initial and final states sorted.
	Nft(Vec<u32>),
	/// The canonical transducer and its state map.
	NftWithMap(Vec<u32>, Vec<u32>),
	/// A libmata transducer retained for relation equality, with its flat structural metadata.
	NftRelationCpp {
		words: Vec<u32>,
		aut: CppNft,
		jump_mode: JumpMode,
	},
	/// The flat structural metadata of a mata-core transducer compared by relation equality.
	NftRelationRust {
		words: Vec<u32>,
		jump_mode: JumpMode,
	},
	Bool(bool),
	NftAnswer {
		answer: bool,
		tuple_valid: bool,
		flat_valid: bool,
		semantic_valid: bool,
	},
	Num(u64),
	Words(Vec<u32>),
	/// Text, or the kind and the message of the exception instead.
	Text(Result<Vec<u8>, String>),
}

impl PartialEq for Canon {
	fn eq(&self, other: &Self) -> bool {
		fn relation_eq(
			cpp_words: &[u32],
			cpp: &CppNft,
			rust_words: &[u32],
			jump_mode: JumpMode,
		) -> bool {
			let cpp_levels = flat::decode_nft(cpp_words)
				.expect("complete encoding")
				.levels
				.num_levels;
			let rust_levels = flat::decode_nft(rust_words)
				.expect("complete encoding")
				.levels
				.num_levels;
			cpp_levels == rust_levels && crate::ops::relations_equal(cpp, rust_words, jump_mode)
		}
		match (self, other) {
			(Self::Nfa(lhs), Self::Nfa(rhs))
			| (Self::Nft(lhs), Self::Nft(rhs))
			| (Self::NftRelationCpp { words: lhs, .. }, Self::NftRelationCpp { words: rhs, .. })
			| (
				Self::NftRelationRust { words: lhs, .. },
				Self::NftRelationRust { words: rhs, .. },
			)
			| (Self::Words(lhs), Self::Words(rhs)) => lhs == rhs,
			(Self::NoNfa, Self::NoNfa) => true,
			(Self::Text(lhs), Self::Text(rhs)) => lhs == rhs,
			(
				Self::NftRelationCpp {
					words: cpp_words,
					aut,
					jump_mode: cpp_mode,
				},
				Self::NftRelationRust {
					words: rust_words,
					jump_mode: rust_mode,
				},
			)
			| (
				Self::NftRelationRust {
					words: rust_words,
					jump_mode: rust_mode,
				},
				Self::NftRelationCpp {
					words: cpp_words,
					aut,
					jump_mode: cpp_mode,
				},
			) => cpp_mode == rust_mode && relation_eq(cpp_words, aut, rust_words, *cpp_mode),
			(Self::Bool(lhs), Self::Bool(rhs)) => lhs == rhs,
			(Self::Num(lhs), Self::Num(rhs)) => lhs == rhs,
			(Self::NfaWithMap(lhs, lhs_map), Self::NfaWithMap(rhs, rhs_map))
			| (Self::NftWithMap(lhs, lhs_map), Self::NftWithMap(rhs, rhs_map)) => {
				lhs == rhs && lhs_map == rhs_map
			}
			(Self::NftAnswer { answer: lhs, .. }, Self::NftAnswer { answer: rhs, .. }) => {
				lhs == rhs
			}
			_ => false,
		}
	}
}

impl Eq for Canon {}

/// Sorts the initial and the final states of a flat encoding.
fn sort_initial_final(words: &mut [u32]) {
	let num_initial = words[1] as usize;
	words[2..2 + num_initial].sort_unstable();
	let at = 2 + num_initial;
	let num_final = words[at] as usize;
	words[at + 1..at + 1 + num_final].sort_unstable();
}

impl Canon {
	fn of_flat(mut words: Vec<u32>) -> Canon {
		sort_initial_final(&mut words);
		Canon::Nfa(words)
	}

	fn of_nfa_and_map(mut words: Vec<u32>, map: Vec<u32>) -> Canon {
		sort_initial_final(&mut words);
		Canon::NfaWithMap(words, map)
	}

	fn of_flat_nft(mut words: Vec<u32>) -> Canon {
		sort_initial_final(&mut words);
		Canon::Nft(words)
	}

	fn of_nft_and_map(mut words: Vec<u32>, map: Vec<u32>) -> Canon {
		sort_initial_final(&mut words);
		Canon::NftWithMap(words, map)
	}

	fn summary(&self) -> Value {
		match self {
			Canon::Nfa(words) => {
				let aut = flat::decode(words).expect("complete encoding");
				json!({"states": aut.num_states(), "transitions": aut.delta.num_transitions()})
			}
			Canon::NoNfa => Value::Null,
			Canon::NfaWithMap(words, map) => {
				let aut = flat::decode(words).expect("complete encoding");
				json!({"states": aut.num_states(), "transitions": aut.delta.num_transitions(),
					"map_words": map.len()})
			}
			Canon::Nft(words)
			| Canon::NftRelationCpp { words, .. }
			| Canon::NftRelationRust { words, .. } => {
				let nft = flat::decode_nft(words).expect("complete encoding");
				json!({
					"states": nft.num_states(),
					"transitions": nft.aut.delta.num_transitions(),
					"levels": nft.levels.num_levels,
				})
			}
			Canon::NftWithMap(words, map) => {
				let nft = flat::decode_nft(words).expect("complete encoding");
				json!({"states": nft.num_states(), "transitions": nft.aut.delta.num_transitions(),
					"levels": nft.levels.num_levels, "map_words": map.len()})
			}
			Canon::Bool(value) => json!(value),
			Canon::NftAnswer {
				answer,
				tuple_valid,
				flat_valid,
				semantic_valid,
			} => {
				json!({"answer": answer, "tuple_valid": tuple_valid, "flat_valid": flat_valid,
					"semantic_valid": semantic_valid})
			}
			Canon::Num(value) => json!(value),
			Canon::Words(words) => json!({"len": words.len()}),
			Canon::Text(Ok(text)) => json!({"len": text.len()}),
			Canon::Text(Err(error)) => json!({"error": error}),
		}
	}

	/// What `--dump` writes: text as it is, an exception's message, or the summary of anything else.
	fn dump(&self) -> std::borrow::Cow<'_, [u8]> {
		match self {
			Canon::Text(Ok(text)) => text.as_slice().into(),
			Canon::Text(Err(error)) => error.as_bytes().into(),
			other => other.summary().to_string().into_bytes().into(),
		}
	}
}

/// One kind of input on both sides: NFAs or NFTs.
trait Kind: Sized {
	/// The libmata side.
	type Cpp: Clone;

	/// The libmata input of the flat encoding `words`.
	fn cpp_from_flat(words: &[u32]) -> Option<Self::Cpp>;
	/// The flat encoding of a libmata input.
	fn cpp_to_flat(aut: &Self::Cpp) -> Vec<u32>;
	/// Runs a preparation step on a libmata input.
	fn prepare(aut: &mut Self::Cpp, step: &str) -> Prepared;
	/// The mata-core input of the flat encoding `words`.
	fn decode(words: &[u32]) -> Self;
	/// The comparable form of a flat encoding of this kind.
	fn canon(words: Vec<u32>) -> Canon;
	/// The flat encoding of a mata-core input.
	fn encode(&self) -> Vec<u32>;
	/// The size of a mata-core input.
	fn size(&self) -> Value;

	/// The number of tape levels (for NFT operand constraints).
	fn num_levels(&self) -> Option<usize> {
		None
	}

	fn as_nfa(&self) -> Option<&Nfa> {
		None
	}

	fn as_nft(&self) -> Option<&Nft> {
		None
	}
}

impl Kind for Nfa {
	type Cpp = CppNfa;

	fn cpp_from_flat(words: &[u32]) -> Option<CppNfa> {
		CppNfa::from_flat(words)
	}

	fn cpp_to_flat(aut: &CppNfa) -> Vec<u32> {
		aut.to_flat()
	}

	fn prepare(aut: &mut CppNfa, step: &str) -> Prepared {
		aut.prepare(step)
	}

	fn decode(words: &[u32]) -> Nfa {
		flat::decode(words).expect("complete encoding")
	}

	fn canon(words: Vec<u32>) -> Canon {
		Canon::of_flat(words)
	}

	fn encode(&self) -> Vec<u32> {
		flat::encode(self)
	}

	fn size(&self) -> Value {
		json!({"states": self.num_states(), "transitions": self.delta.num_transitions()})
	}

	fn as_nfa(&self) -> Option<&Nfa> {
		Some(self)
	}
}

impl Kind for Nft {
	type Cpp = CppNft;

	fn cpp_from_flat(words: &[u32]) -> Option<CppNft> {
		CppNft::from_flat(words)
	}

	fn cpp_to_flat(aut: &CppNft) -> Vec<u32> {
		aut.to_flat()
	}

	fn prepare(aut: &mut CppNft, step: &str) -> Prepared {
		aut.prepare(step)
	}

	fn decode(words: &[u32]) -> Nft {
		flat::decode_nft(words).expect("complete encoding")
	}

	fn canon(words: Vec<u32>) -> Canon {
		Canon::of_flat_nft(words)
	}

	fn encode(&self) -> Vec<u32> {
		flat::encode_nft(self)
	}

	fn size(&self) -> Value {
		json!({
			"states": self.num_states(),
			"transitions": self.aut.delta.num_transitions(),
			"levels": self.levels.num_levels,
		})
	}

	fn num_levels(&self) -> Option<usize> {
		Some(self.levels.num_levels)
	}

	fn as_nft(&self) -> Option<&Nft> {
		Some(self)
	}
}

fn canon_nft_answer<K: Kind>(answer: &ops::NftAnswer, inputs: &[K]) -> Canon {
	let lhs = inputs[0].as_nft().expect("an NFT query");
	let rhs = inputs.get(1).and_then(Kind::as_nft);
	let (tuple_valid, flat_valid, semantic_valid) = answer.validate(lhs, rhs);
	Canon::NftAnswer {
		answer: answer.answer,
		tuple_valid,
		flat_valid,
		semantic_valid,
	}
}

fn canon_nfaintv_answer<K: Kind>(answer: &ops::NfaIntvAnswer, inputs: &[K]) -> Canon {
	let lhs = inputs[0].as_nfa().expect("an interval-NFA query");
	let rhs = inputs[1].as_nfa().expect("an interval-NFA query");
	assert!(answer.validate(lhs, rhs), "invalid interval-NFA witness");
	Canon::Bool(answer.answer)
}

fn canon_cpp<K: Kind>(out: CppOut, inputs: &[K::Cpp], rust_inputs: &[K]) -> Canon {
	match out {
		CppOut::Nfa(aut) => Canon::of_flat(aut.to_flat()),
		CppOut::OptionalNfa(aut) => aut.map_or(Canon::NoNfa, |aut| Canon::of_flat(aut.to_flat())),
		CppOut::NfaWithMap(aut, map) => Canon::of_nfa_and_map(aut.to_flat(), map),
		CppOut::Nft(aut) => Canon::of_flat_nft(aut.to_flat()),
		CppOut::NftWithMap(aut, map) => Canon::of_nft_and_map(
			aut.as_ref()
				.map_or_else(|| K::cpp_to_flat(&inputs[0]), CppNft::to_flat),
			map,
		),
		CppOut::NftRelation(aut, jump_mode) => Canon::NftRelationCpp {
			words: aut.to_flat(),
			aut,
			jump_mode,
		},
		CppOut::Simulation(relation) => Canon::Words(relation.words()),
		CppOut::NftAnswer(answer) => canon_nft_answer(&answer, rust_inputs),
		CppOut::NfaIntvAnswer(answer) => canon_nfaintv_answer(&answer, rust_inputs),
		CppOut::Bool(value) => Canon::Bool(value),
		CppOut::Num(value) => Canon::Num(value),
		CppOut::Words(words) | CppOut::TimedWords(_, words) => Canon::Words(words),
		CppOut::Text(text) => Canon::Text(
			text.map(|text| text.bytes().to_vec())
				.map_err(|error| String::from_utf8_lossy(error.bytes()).into_owned()),
		),
		CppOut::InPlace => K::canon(K::cpp_to_flat(&inputs[0])),
	}
}

fn canon_rust<K: Kind>(out: RustOut, inputs: &[K]) -> Canon {
	match out {
		RustOut::Nfa(aut) => Canon::of_flat(flat::encode(&aut)),
		RustOut::OptionalNfa(aut) => {
			aut.map_or(Canon::NoNfa, |aut| Canon::of_flat(flat::encode(&aut)))
		}
		RustOut::NfaWithMap(aut, map) => Canon::of_nfa_and_map(flat::encode(&aut), map),
		RustOut::Nft(aut) => Canon::of_flat_nft(flat::encode_nft(&aut)),
		RustOut::NftWithMap(aut, map) => Canon::of_nft_and_map(
			aut.as_ref()
				.map_or_else(|| inputs[0].encode(), flat::encode_nft),
			map,
		),
		RustOut::NftRelation(aut, jump_mode) => Canon::NftRelationRust {
			words: flat::encode_nft(&aut),
			jump_mode,
		},
		RustOut::Simulation(relation) => Canon::Words(ops::simulation_words(&relation)),
		RustOut::NftAnswer(answer) => canon_nft_answer(&answer, inputs),
		RustOut::NfaIntvAnswer(answer) => canon_nfaintv_answer(&answer, inputs),
		RustOut::Bool(value) => Canon::Bool(value),
		RustOut::Num(value) => Canon::Num(value),
		RustOut::Words(words) | RustOut::TimedWords(_, words) => Canon::Words(words),
		RustOut::Text(text) => Canon::Text(text.map(String::into_bytes)),
		RustOut::InPlace => K::canon(inputs[0].encode()),
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
	Cpp,
	Rust,
	/// libmata again: the noise of the measurement.
	Control,
}

impl Variant {
	fn name(self) -> &'static str {
		match self {
			Variant::Cpp => "cpp",
			Variant::Rust => "rust",
			Variant::Control => "cpp2",
		}
	}
}

/// The inputs of both sides.
struct Inputs<K: Kind> {
	cpp: Vec<K::Cpp>,
	rust: Vec<K>,
}

/// One run of a variant: the time, and the result when `keep` asks for it.
///
/// Every run gets fresh copies of the inputs, made before the clock starts: libmata caches derived facts in
/// its `Delta` (determinism, used symbols), which a reused input would hand to the second and later runs
/// for free, and in-place operations change their inputs. A copy drops those caches (libmata's copy keeps
/// only the transition count, which it maintains on every change).
fn run_once<K: Kind + Clone>(
	spec: &Spec<K::Cpp, K>,
	inputs: &Inputs<K>,
	variant: Variant,
	keep: bool,
) -> (f64, Option<Canon>) {
	match variant {
		Variant::Cpp | Variant::Control => {
			let mut work = inputs.cpp.clone();
			let start = Instant::now();
			let out = call_cpp(spec, &mut work);
			let elapsed = match out {
				CppOut::TimedWords(seconds, _) => seconds,
				_ => start.elapsed().as_secs_f64(),
			};
			(elapsed, keep.then(|| canon_cpp(out, &work, &inputs.rust)))
		}
		Variant::Rust => {
			let mut work = inputs.rust.clone();
			let start = Instant::now();
			let out = call_rust(spec, &mut work);
			let elapsed = match out {
				RustOut::TimedWords(seconds, _) => seconds,
				_ => start.elapsed().as_secs_f64(),
			};
			(elapsed, keep.then(|| canon_rust(out, &work)))
		}
	}
}

/// Re-panics anything but the glue's skip sentinel, which callers turn into a skip.
fn forward_or_skip(payload: Box<dyn std::any::Any + Send>) -> ! {
	if payload
		.downcast_ref::<&str>()
		.is_some_and(|m| *m == "SKIPPED_INPUT")
	{
		panic!("SKIPPED_INPUT");
	}
	std::panic::resume_unwind(payload)
}

fn call_cpp<K: Kind>(spec: &Spec<K::Cpp, K>, work: &mut [K::Cpp]) -> CppOut {
	std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (spec.cpp)(work)))
		.unwrap_or_else(|payload| forward_or_skip(payload))
}

fn call_rust<K: Kind>(spec: &Spec<K::Cpp, K>, work: &mut [K]) -> RustOut {
	std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (spec.rust)(work)))
		.unwrap_or_else(|payload| forward_or_skip(payload))
}

/// Runs the operation once, turning the glue's skip sentinel into an error for the caller.
///
/// # Errors
/// The sentinel, when the input does not apply to the operation.
fn run_one_checked<K: Kind + Clone>(
	spec: &Spec<K::Cpp, K>,
	inputs: &Inputs<K>,
	variant: Variant,
	keep: bool,
) -> Result<(f64, Option<Canon>), &'static str> {
	std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
		Ok(run_once(spec, inputs, variant, keep))
	}))
	.unwrap_or_else(|payload| {
		if payload
			.downcast_ref::<&str>()
			.is_some_and(|m| *m == "SKIPPED_INPUT")
		{
			return Err("SKIPPED_INPUT");
		}
		forward_or_skip(payload)
	})
}

fn median(times: &mut [f64]) -> f64 {
	times.sort_by(f64::total_cmp);
	times[times.len() / 2]
}

struct RunOptions {
	member: usize,
	budget: f64,
	max_reps: usize,
	check_only: bool,
	control: bool,
	/// On a mismatch of `run`, both outputs are written to this prefix plus `.cpp` and `.rust`.
	dump: Option<PathBuf>,
}

fn run_options(args: &[String]) -> Option<RunOptions> {
	let mut options = RunOptions {
		member: 0,
		budget: 0.3,
		max_reps: 200,
		check_only: false,
		control: false,
		dump: None,
	};
	let mut rest = args.iter();
	while let Some(arg) = rest.next() {
		match arg.as_str() {
			"--member" => options.member = rest.next()?.parse().ok()?,
			"--budget" => options.budget = rest.next()?.parse().ok()?,
			"--max-reps" => options.max_reps = rest.next()?.parse().ok()?,
			"--check-only" => options.check_only = true,
			"--control" => options.control = true,
			"--dump" => options.dump = Some(PathBuf::from(rest.next()?)),
			_ => return None,
		}
	}
	Some(options)
}

/// The inputs of `spec` from a group, prepared by libmata; `Err` names why the operation does not apply.
fn load_inputs<K: Kind>(
	spec: &Spec<K::Cpp, K>,
	group: &[u32],
	member: usize,
) -> Result<Inputs<K>, &'static str> {
	let members = flat::split_group(group).map_err(|_| "truncated group")?;
	let chosen: Vec<&[u32]> = match spec.arity {
		0 => members,
		1 => vec![*members.get(member).ok_or("no such member")?],
		arity => {
			if members.len() < arity {
				return Err("too few automata");
			}
			members[..arity].to_vec()
		}
	};
	let mut cpp = Vec::with_capacity(chosen.len());
	for words in chosen {
		let mut aut = K::cpp_from_flat(words).expect("invalid flat input");
		for &step in spec
			.prepare
			.iter()
			.filter(|&&step| step != REQUIRE_EQUAL_LEVELS)
		{
			if K::prepare(&mut aut, step) == Prepared::Skip {
				return Err("skipped by preparation");
			}
		}
		cpp.push(aut);
	}
	// Both sides get the prepared automata, in libmata's numbering.
	let rust: Vec<K> = cpp
		.iter()
		.map(|aut| K::decode(&K::cpp_to_flat(aut)))
		.collect();
	if spec.prepare.contains(&REQUIRE_EQUAL_LEVELS)
		&& rust
			.windows(2)
			.any(|pair| pair[0].num_levels() != pair[1].num_levels())
	{
		return Err("operands require equal tape counts");
	}
	Ok(Inputs { cpp, rust })
}

/// Rust correctness and whether the native result is comparable. The decisions have to agree, and a counterexample
/// has to separate the flat relations, where EPSILON is a letter; its tuple may still be in both.
fn compare_nft_answer(
	cpp: &Canon,
	rust: &Canon,
	report: &mut Value,
	decision_equal: bool,
) -> Option<(bool, bool)> {
	let (
		Canon::NftAnswer {
			tuple_valid: cpp_tuple,
			flat_valid: cpp_flat,
			semantic_valid: cpp_semantic,
			..
		},
		Canon::NftAnswer {
			tuple_valid: rust_tuple,
			flat_valid: rust_flat,
			semantic_valid: rust_semantic,
			..
		},
	) = (cpp, rust)
	else {
		return None;
	};
	report["decision_ok"] = json!(decision_equal);
	report["native_tuple_ok"] = json!(cpp_tuple);
	report["tuple_ok"] = json!(rust_tuple);
	report["flat_ok"] = json!(rust_flat);
	report["semantic_ok"] = json!(rust_semantic);
	report["rust_out"] = rust.summary();
	let time_comparable = decision_equal && *cpp_semantic && *cpp_flat;
	report["time_comparable"] = json!(time_comparable);
	Some((
		*rust_semantic && *rust_flat && decision_equal,
		time_comparable,
	))
}

fn run<K: Kind + Clone>(spec: &Spec<K::Cpp, K>, group_path: &Path, options: &RunOptions) -> Value {
	let group = flat::read_words(group_path).expect("readable group file");
	let mut report = json!({
		"op": spec.name,
		"instance": group_path.display().to_string(),
		"in_place": spec.mutates,
		"member": options.member,
	});
	let inputs = match load_inputs(spec, &group, options.member) {
		Ok(inputs) => inputs,
		Err(reason) => {
			report["skip"] = json!(reason);
			return report;
		}
	};
	report["in"] = json!(inputs.rust.iter().map(K::size).collect::<Vec<_>>());

	let mut variants = vec![Variant::Cpp, Variant::Rust];
	if options.control && !options.check_only {
		variants.push(Variant::Control);
	}
	// Alternate which side runs first between instances: the first run of a process pays for warming up.
	let offset = group_path.file_name().map_or(0, |name| {
		name.as_encoded_bytes()
			.iter()
			.map(|&b| usize::from(b))
			.sum()
	}) + options.member;
	let mut times: Vec<Vec<f64>> = vec![Vec::new(); variants.len()];
	let mut results: Vec<Option<Canon>> = vec![None, None];
	for i in 0..2 {
		let index = (i + offset) % 2;
		let (elapsed, canon) = match run_one_checked(spec, &inputs, variants[index], true) {
			Ok(outcome) => outcome,
			Err(reason) => {
				report["skip"] = json!(reason);
				return report;
			}
		};
		times[index].push(elapsed);
		results[index] = canon;
	}
	let (cpp_result, rust_result) = (
		results[0].take().expect("ran"),
		results[1].take().expect("ran"),
	);
	let decision_or_output_equal = cpp_result == rust_result;
	let (ok, time_comparable) = compare_nft_answer(
		&cpp_result,
		&rust_result,
		&mut report,
		decision_or_output_equal,
	)
	.unwrap_or((decision_or_output_equal, decision_or_output_equal));
	report["ok"] = json!(ok);
	report["out"] = cpp_result.summary();
	if !ok {
		report["rust_out"] = rust_result.summary();
		if let Some(prefix) = &options.dump {
			for (extension, result) in [("cpp", &cpp_result), ("rust", &rust_result)] {
				let mut path = prefix.clone().into_os_string();
				path.push(format!(".{extension}"));
				std::fs::write(&path, result.dump()).expect("writable dump file");
			}
		}
	}
	if options.check_only || !ok || !time_comparable {
		return report;
	}
	drop(cpp_result);
	drop(rust_result);
	{
		let start = Instant::now();
		let mut round = 0;
		loop {
			if options.control && round == 0 {
				let (elapsed, _) = run_once(spec, &inputs, Variant::Control, false);
				times[2].push(elapsed);
			}
			let done = times.iter().map(Vec::len).min().unwrap_or(0);
			let spent = start.elapsed().as_secs_f64();
			if done >= options.max_reps
				|| spent >= options.budget * f64::from(variants.len() as u32)
			{
				break;
			}
			round += 1;
			for i in 0..variants.len() {
				let index = (i + round + offset) % variants.len();
				let (elapsed, _) = run_once(spec, &inputs, variants[index], false);
				times[index].push(elapsed);
			}
		}
	}
	for (variant, samples) in variants.iter().zip(&mut times) {
		report[variant.name()] = json!(median(samples));
	}
	report["reps"] = json!(times.iter().map(Vec::len).min());
	report
}

fn usage() -> ExitCode {
	eprintln!(
		"usage: mata-core-bench list\n       mata-core-bench prep OUT.grp FILE.mata...\n       \
		 mata-core-bench prep-nft OUT.grp FILE.mata\n       \
		 mata-core-bench run OP GROUP.grp [--member K] [--budget SECONDS] [--max-reps N] [--check-only] \
		 [--control] [--dump PREFIX]\n       mata-core-bench regex-parse FILE.tsv [--budget SECONDS] [--max-reps N] [--check-only] [--control]\n       mata-core-bench parse KIND FILE.mata [--budget SECONDS] [--max-reps N] \
		 [--check-only] [--control]\n       KIND: nfa, nft, numeric-nfa, numeric-nft"
	);
	ExitCode::from(2)
}

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let specs = ops::all();
	match args.first().map(String::as_str) {
		Some("list") => {
			for spec in &specs {
				println!("{} {} {}", spec.name(), spec.arity(), spec.kind());
			}
			ExitCode::SUCCESS
		}
		Some("prep") if args.len() >= 3 => {
			let paths: Vec<&Path> = args[2..].iter().map(Path::new).collect();
			let Some(group) = cpp::load_group(&paths) else {
				return ExitCode::FAILURE;
			};
			flat::write_words(Path::new(&args[1]), &group).expect("writable output");
			ExitCode::SUCCESS
		}
		Some("prep-nft") if args.len() == 3 => {
			let Some(group) = cpp::load_nft_group(Path::new(&args[2])) else {
				return ExitCode::FAILURE;
			};
			flat::write_words(Path::new(&args[1]), &group).expect("writable output");
			ExitCode::SUCCESS
		}
		Some("regex-parse") if args.len() >= 2 => {
			let Some(options) = run_options(&args[2..]) else {
				return usage();
			};
			let report = ops::regex_parse::run(Path::new(&args[1]), &options);
			println!("{report}");
			if report["ok"] == true {
				ExitCode::SUCCESS
			} else {
				ExitCode::FAILURE
			}
		}
		Some("parse") if args.len() >= 3 => {
			let Some(options) = run_options(&args[3..]) else {
				return usage();
			};
			let Some(kind) = parser::Kind::parse(&args[1]) else {
				return usage();
			};
			let report = parser::run(kind, Path::new(&args[2]), &options);
			println!("{report}");
			if report["ok"] == true {
				ExitCode::SUCCESS
			} else {
				ExitCode::FAILURE
			}
		}
		Some("run") if args.len() >= 3 => {
			let Some(spec) = specs.iter().find(|spec| spec.name() == args[1]) else {
				eprintln!("unknown operation {}", args[1]);
				return ExitCode::from(2);
			};
			let Some(options) = run_options(&args[3..]) else {
				return usage();
			};
			let path = PathBuf::from(&args[2]);
			let report = match spec {
				AnySpec::Nfa(spec) => run(spec, &path, &options),
				AnySpec::Nft(spec) => run(spec, &path, &options),
			};
			println!("{report}");
			ExitCode::SUCCESS
		}
		_ => usage(),
	}
}
