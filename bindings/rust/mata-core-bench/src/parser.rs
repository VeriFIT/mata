//! Compare the two parsers on original `.mata` text, before conversion to a flat group.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use mata_core::ops::{
	inclusion,
	mata_parser::{self, Alphabet},
	nft_inclusion,
};
use mata_core::{DONT_CARE, JumpMode, Nfa, Nft};
use mata_sys::{ffi, nft::ffi as nft};
use serde_json::{Value, json};

use super::{RunOptions, Variant, median};

#[derive(Clone, Copy)]
pub(crate) enum Kind {
	Nfa(bool),
	Nft(bool),
}

impl Kind {
	pub(crate) fn parse(text: &str) -> Option<Self> {
		Some(match text {
			"nfa" => Self::Nfa(false),
			"nft" => Self::Nft(false),
			"numeric-nfa" => Self::Nfa(true),
			"numeric-nft" => Self::Nft(true),
			_ => return None,
		})
	}

	fn name(self) -> &'static str {
		match self {
			Self::Nfa(false) => "parse_nfa",
			Self::Nfa(true) => "parse_numeric_nfa",
			Self::Nft(false) => "parse_nft",
			Self::Nft(true) => "parse_numeric_nft",
		}
	}
}

fn copy_automaton(aut: &ffi::Automaton) -> Nfa {
	let states = ffi::num_states(aut);
	let mut nfa = Nfa::with_states(states);
	for &state in ffi::initial_states(aut) {
		nfa.initial.insert(state);
	}
	for &state in ffi::final_states(aut) {
		nfa.final_.insert(state);
	}
	for source in 0..states as u32 {
		for index in 0..ffi::num_symbol_posts(aut, source) {
			let symbol = ffi::symbol_post_symbol(aut, source, index).expect("valid symbol post");
			for &target in ffi::symbol_post_targets(aut, source, index).expect("valid symbol post")
			{
				nfa.add_transition(source, symbol, target);
			}
		}
	}
	nfa
}

struct Parsed<T> {
	result: Result<T, String>,
	names: BTreeMap<String, u32>,
}

fn cpp_nfas(text: &str, numeric: bool, keep: bool) -> (f64, Option<Parsed<Vec<Nfa>>>) {
	let (mut names, mut symbols) = (Vec::new(), Vec::new());
	let begin = Instant::now();
	let parsed = black_box(ffi::parse_mata(
		text,
		numeric,
		&[],
		&[],
		0,
		&mut names,
		&mut symbols,
	));
	let elapsed = begin.elapsed().as_secs_f64();
	(
		elapsed,
		keep.then(|| Parsed {
			result: parsed
				.map(|mut parsed| {
					(0..ffi::parsed_len(&parsed))
						.map(|index| {
							let nfa = ffi::parsed_take(parsed.pin_mut(), index)
								.expect("freshly parsed NFA");
							copy_automaton(ffi::nfa_automaton(&nfa))
						})
						.collect()
				})
				.map_err(|error| error.what().to_owned()),
			names: names.into_iter().zip(symbols).collect(),
		}),
	)
}

fn cpp_nfts(text: &str, numeric: bool, keep: bool) -> (f64, Option<Parsed<Vec<Nft>>>) {
	let (mut names, mut symbols) = (Vec::new(), Vec::new());
	let begin = Instant::now();
	let parsed = black_box(nft::nft_parse_mata(
		text,
		numeric,
		&[],
		&[],
		0,
		&mut names,
		&mut symbols,
	));
	let elapsed = begin.elapsed().as_secs_f64();
	(
		elapsed,
		keep.then(|| Parsed {
			result: parsed
				.map(|mut parsed| {
					(0..nft::nft_parsed_len(&parsed))
						.map(|index| {
							let nft = nft::nft_parsed_take(parsed.pin_mut(), index)
								.expect("freshly parsed NFT");
							let mut aut = Nft::from_nfa(
								copy_automaton(nft::nft_automaton(&nft)),
								nft::nft_num_levels(&nft),
								0,
							);
							for state in 0..aut.num_states() as u32 {
								aut.levels.set(
									state,
									nft::nft_level(&nft, state).expect("valid state") as u32,
								);
							}
							aut
						})
						.collect()
				})
				.map_err(|error| error.what().to_owned()),
			names: names.into_iter().zip(symbols).collect(),
		}),
	)
}

fn rust<T>(
	text: &str,
	numeric: bool,
	keep: bool,
	parse: fn(&str, Option<&mut Alphabet>) -> Result<T, mata_parser::ParseError>,
) -> (f64, Option<Parsed<T>>) {
	let mut alphabet = Alphabet::default();
	let begin = Instant::now();
	let result = black_box(parse(text, (!numeric).then_some(&mut alphabet)));
	let elapsed = begin.elapsed().as_secs_f64();
	(
		elapsed,
		keep.then(|| Parsed {
			result: result.map_err(|error| error.to_string()),
			names: alphabet
				.names()
				.map(|(name, symbol)| (name.to_owned(), symbol))
				.collect(),
		}),
	)
}

fn compare<T>(
	cpp: Parsed<Vec<T>>,
	rust: Parsed<Vec<T>>,
	compare_one: impl Fn(&T, &T) -> (bool, bool),
	summary: impl Fn(&T) -> Value,
	report: &mut Value,
) -> bool {
	match (cpp.result, rust.result) {
		(Ok(cpp_auts), Ok(rust_auts)) => {
			let checks: Vec<_> = cpp_auts
				.iter()
				.zip(&rust_auts)
				.map(|(c, r)| compare_one(c, r))
				.collect();
			let names_ok = cpp.names == rust.names;
			let count_ok = cpp_auts.len() == rust_auts.len();
			let ok = names_ok && count_ok && checks.iter().all(|&(matches, _)| matches);
			report["ok"] = json!(ok);
			report["identical"] = json!(count_ok && checks.iter().all(|&(_, identical)| identical));
			report["out"] = json!(cpp_auts.iter().map(&summary).collect::<Vec<_>>());
			if !ok {
				report["first_mismatch"] = json!(checks.iter().position(|&(matches, _)| !matches));
				report["rust_out"] = json!(rust_auts.iter().map(summary).collect::<Vec<_>>());
				if !names_ok {
					report["cpp_names"] = json!(cpp.names);
					report["rust_names"] = json!(rust.names);
				}
			}
			ok
		}
		(cpp, rust) => {
			let ok = cpp.is_err() && rust.is_err();
			report["ok"] = json!(ok);
			report["cpp_error"] = json!(cpp.err());
			report["rust_error"] = json!(rust.err());
			false
		}
	}
}

fn compare_nft(cpp: &Nft, rust: &Nft) -> (bool, bool) {
	let expanded = rust.contains_jump_transitions().then(|| {
		rust.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
			.expect("validated transducer")
	});
	let rust = expanded.as_ref().unwrap_or(rust);
	let identical = cpp.is_identical(rust);
	(
		identical
			|| nft_inclusion::are_equivalent(cpp, rust, JumpMode::RepeatSymbol).unwrap_or(false),
		identical,
	)
}

fn sample(
	mut run: impl FnMut(Variant) -> f64,
	offset: usize,
	options: &RunOptions,
	report: &mut Value,
) {
	let variants =
		&([Variant::Cpp, Variant::Rust, Variant::Control])[..if options.control { 3 } else { 2 }];
	let mut times: Vec<Vec<f64>> = vec![Vec::new(); variants.len()];
	let begin = Instant::now();
	for round in 0..options.max_reps.max(1) {
		for index in 0..variants.len() {
			let index = (index + offset + round) % variants.len();
			times[index].push(run(variants[index]));
		}
		if begin.elapsed().as_secs_f64() >= options.budget * f64::from(variants.len() as u32) {
			break;
		}
	}
	report["reps"] = json!(times[0].len());
	for (&variant, times) in variants.iter().zip(&mut times) {
		report[variant.name()] = json!(median(times));
	}
}

pub(crate) fn run(kind: Kind, path: &Path, options: &RunOptions) -> Value {
	let text = std::fs::read_to_string(path).expect("readable .mata file");
	let mut report = json!({"op": kind.name(), "instance": path, "bytes": text.len()});
	let offset: usize = path
		.file_name()
		.unwrap_or_default()
		.as_encoded_bytes()
		.iter()
		.map(|&byte| usize::from(byte))
		.sum();
	match kind {
		Kind::Nfa(numeric) => {
			let cpp = |keep| cpp_nfas(&text, numeric, keep);
			let rust = |keep| rust(&text, numeric, keep, mata_parser::parse_nfas);
			if compare(
				cpp(true).1.unwrap(),
				rust(true).1.unwrap(),
				|cpp, rust| {
					let identical = cpp.is_identical(rust);
					(identical || inclusion::are_equivalent(cpp, rust), identical)
				},
				|aut| json!({"states": aut.num_states(), "transitions": aut.delta.num_transitions()}),
				&mut report,
			) && !options.check_only
			{
				sample(
					|variant| {
						if variant == Variant::Rust {
							rust(false).0
						} else {
							cpp(false).0
						}
					},
					offset,
					options,
					&mut report,
				);
			}
		}
		Kind::Nft(numeric) => {
			let cpp = |keep| cpp_nfts(&text, numeric, keep);
			let rust = |keep| rust(&text, numeric, keep, mata_parser::parse_nfts);
			if compare(
				cpp(true).1.unwrap(),
				rust(true).1.unwrap(),
				compare_nft,
				|aut| json!({"states": aut.num_states(), "transitions": aut.aut.delta.num_transitions(), "levels": aut.levels.num_levels}),
				&mut report,
			) && !options.check_only
			{
				sample(
					|variant| {
						if variant == Variant::Rust {
							rust(false).0
						} else {
							cpp(false).0
						}
					},
					offset,
					options,
					&mut report,
				);
			}
		}
	}
	report
}
