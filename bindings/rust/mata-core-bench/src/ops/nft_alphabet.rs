use std::fmt::Write as _;

use mata_core::nft::Level;
use mata_core::ops::inclusion::used_symbols;
use mata_core::ops::nft_alphabet::are_equivalent_with_alphabet;
use mata_core::ops::nft_alphabet::{
	Alphabet, AlphabetLevels, EnumAlphabet, OnTheFlyAlphabet, add_transition_named,
	create_alphabet, encode_word, get_symbols_to_work_with, is_included_with_alphabet,
	quote_symbol_name, share,
};
use mata_core::ops::nft_inclusion::NftInclusionAlgorithm;
use mata_core::{DONT_CARE, EPSILON, JumpMode, Nft, Symbol};

use super::{CppOut, NftSpec, REQUIRE_EQUAL_LEVELS, RustOut};
use crate::cpp::{CppNft, CppText, RawNft, RawText, take_words};

unsafe extern "C" {
	fn mcb_nft_add_transition_named(aut: *const RawNft, explicit_alphabet: bool) -> *mut RawNft;
	fn mcb_nft_symbols_to_work_with(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_create_alphabet(lhs: *const RawNft, rhs: *const RawNft, len: *mut usize)
	-> *mut u32;
	fn mcb_nft_encode_word(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_alphabet_mutations() -> *mut RawText;
	fn mcb_nft_is_included_alphabet(
		lhs: *const RawNft,
		rhs: *const RawNft,
		mode: u8,
		naive: bool,
		alphabet: u8,
	) -> i32;
	fn mcb_nft_are_equivalent_alphabet(
		lhs: *const RawNft,
		rhs: *const RawNft,
		mode: u8,
		naive: bool,
		alphabet: u8,
	) -> i32;
}

fn ordinary_used(aut: &Nft) -> Vec<Symbol> {
	let mut symbols = used_symbols(&aut.aut.delta);
	symbols.retain(|&symbol| symbol < DONT_CARE);
	symbols
}

fn name_of(symbol: Symbol) -> String {
	match symbol {
		EPSILON => "<eps>".to_owned(),
		DONT_CARE => "<dntcr>".to_owned(),
		_ => format!("s{symbol}"),
	}
}

/// As `make_levels` in `cpp/ops/nft-alphabet.cc`: level 1 has its own alphabet from 5, the others share one
/// from 0, which also names two unused symbols.
fn make_levels(aut: &Nft) -> AlphabetLevels {
	let mut outer = OnTheFlyAlphabet::new(0);
	let mut middle = OnTheFlyAlphabet::new(5);
	for symbol in ordinary_used(aut) {
		outer.translate_symb(&name_of(symbol)).expect("free symbol");
	}
	outer.translate_symb("unused0").expect("free symbol");
	outer.translate_symb("unused1").expect("free symbol");
	for symbol in ordinary_used(aut) {
		middle
			.translate_symb(&name_of(symbol))
			.expect("free symbol");
	}
	let outer = share(Alphabet::OnTheFly(outer));
	let middle = share(Alphabet::OnTheFly(middle));
	let slots = (0..aut.levels.num_levels as Level)
		.map(|level| {
			Some(if level == 1 {
				middle.clone()
			} else {
				outer.clone()
			})
		})
		.collect();
	AlphabetLevels::multi_level(slots)
}

/// As `decision_alphabet` in `cpp/ops/nft-alphabet.cc`: the used ordinary symbols plus two unused ones
/// (kind 1), or without the largest used one (kind 2).
fn decision_alphabet(lhs: &Nft, rhs: &Nft, kind: u8) -> Vec<Symbol> {
	let mut symbols = ordinary_used(lhs);
	symbols.extend(ordinary_used(rhs));
	symbols.sort_unstable();
	symbols.dedup();
	match kind {
		1 => {
			let base = symbols.last().map_or(0, |symbol| symbol + 1);
			symbols.push(base);
			symbols.push(base + 1);
		}
		2 => {
			symbols.pop();
		}
		_ => {}
	}
	symbols
}

fn rust_named(aut: &Nft, explicit_alphabet: bool) -> Nft {
	let alphabets = make_levels(aut);
	let mut result = Nft::with_states(aut.aut.delta.num_states(), aut.levels.num_levels);
	result.levels.levels.clone_from(&aut.levels.levels);
	result.aut.initial.clone_from(&aut.aut.initial);
	result.aut.final_.clone_from(&aut.aut.final_);
	let mut explicit = explicit_alphabet.then(|| Alphabet::OnTheFly(OnTheFlyAlphabet::new(7)));
	for source in 0..aut.aut.delta.num_states() {
		let source = source as u32;
		for post in aut.aut.delta.state_post(source).iter() {
			for &target in &post.targets {
				add_transition_named(
					&mut result,
					Some(&alphabets),
					source,
					&name_of(post.symbol),
					target,
					explicit.as_mut(),
				)
				.expect("an alphabet per level");
			}
		}
	}
	result
}

fn cpp_named(aut: &CppNft, explicit_alphabet: bool) -> CppOut {
	// SAFETY: `aut` is live; the glue returns an owned NFT.
	CppOut::Nft(CppNft::from_raw(unsafe {
		mcb_nft_add_transition_named(aut.as_ptr(), explicit_alphabet)
	}))
}

fn push_symbols(out: &mut Vec<u32>, symbols: &[Symbol]) {
	out.push(symbols.len() as u32);
	out.extend_from_slice(symbols);
}

fn cpp_words(aut: &CppNft) -> CppOut {
	let mut len = 0;
	// SAFETY: `aut` is live; the glue returns an owned word array.
	let words = unsafe { mcb_nft_symbols_to_work_with(aut.as_ptr(), &raw mut len) };
	CppOut::Words(take_words(words, len))
}

fn rust_words(aut: &Nft) -> RustOut {
	let alphabets = make_levels(aut);
	let mut out = Vec::new();
	for level in 0..aut.levels.num_levels as Level {
		let symbols = get_symbols_to_work_with(aut, Some(&alphabets), None, Some(level))
			.expect("an alphabet per level");
		push_symbols(&mut out, &symbols);
	}
	let mut global = OnTheFlyAlphabet::new(0);
	for symbol in ordinary_used(aut) {
		global
			.translate_symb(&name_of(symbol))
			.expect("free symbol");
	}
	let global = AlphabetLevels::global(share(Alphabet::OnTheFly(global)));
	let symbols =
		get_symbols_to_work_with(aut, Some(&global), None, None).expect("the global alphabet");
	push_symbols(&mut out, &symbols);
	let explicit = Alphabet::Enum(EnumAlphabet::new(decision_alphabet(aut, aut, 1)));
	let symbols = get_symbols_to_work_with(aut, Some(&global), Some(&explicit), Some(0))
		.expect("an enumerated alphabet");
	push_symbols(&mut out, &symbols);
	let symbols =
		get_symbols_to_work_with(aut, None, None, None).expect("the used symbols are enumerated");
	push_symbols(&mut out, &symbols);
	push_symbols(&mut out, &create_alphabet([aut]).get_alphabet_symbols());
	RustOut::Words(out)
}

fn cpp_included(lhs: &CppNft, rhs: &CppNft, mode: JumpMode, naive: bool, alphabet: u8) -> CppOut {
	// SAFETY: both NFTs are live for the call.
	let status = unsafe {
		mcb_nft_is_included_alphabet(lhs.as_ptr(), rhs.as_ptr(), mode_code(mode), naive, alphabet)
	};
	assert!(status >= 0, "libmata threw");
	CppOut::Bool(status == 1)
}

fn cpp_equivalent(lhs: &CppNft, rhs: &CppNft, mode: JumpMode, naive: bool, alphabet: u8) -> CppOut {
	// SAFETY: both NFTs are live for the call.
	let status = unsafe {
		mcb_nft_are_equivalent_alphabet(
			lhs.as_ptr(),
			rhs.as_ptr(),
			mode_code(mode),
			naive,
			alphabet,
		)
	};
	assert!(status >= 0, "libmata threw");
	CppOut::Bool(status == 1)
}

fn rust_decision(
	lhs: &Nft,
	rhs: &Nft,
	mode: JumpMode,
	naive: bool,
	alphabet: u8,
	inclusion: bool,
) -> RustOut {
	let alphabet = (alphabet != 0)
		.then(|| Alphabet::Enum(EnumAlphabet::new(decision_alphabet(lhs, rhs, alphabet))));
	let algorithm = if naive {
		NftInclusionAlgorithm::Naive
	} else {
		NftInclusionAlgorithm::Antichains
	};
	let answer = if inclusion {
		is_included_with_alphabet(lhs, rhs, alphabet.as_ref(), algorithm, mode)
	} else {
		are_equivalent_with_alphabet(lhs, rhs, alphabet.as_ref(), algorithm, mode)
	};
	RustOut::Bool(answer.expect("valid levels"))
}

fn mode_code(mode: JumpMode) -> u8 {
	match mode {
		JumpMode::RepeatSymbol => 0,
		JumpMode::AppendDontCares => 1,
		JumpMode::NoJump => 2,
	}
}

fn cpp_created(lhs: &CppNft, rhs: &CppNft) -> CppOut {
	let mut len = 0;
	// SAFETY: both NFTs are live; the glue returns an owned word array.
	let words = unsafe { mcb_nft_create_alphabet(lhs.as_ptr(), rhs.as_ptr(), &raw mut len) };
	CppOut::Words(take_words(words, len))
}

macro_rules! decision_spec {
	($name:expr, $inclusion:literal, $mode:expr, $naive:literal, $kind:literal, $prepare:expr) => {
		NftSpec {
			name: $name,
			arity: 2,
			mutates: false,
			prepare: $prepare,
			cpp: |auts| {
				let (lhs, rhs) = (&auts[0], &auts[1]);
				if $inclusion {
					cpp_included(lhs, rhs, $mode, $naive, $kind)
				} else {
					cpp_equivalent(lhs, rhs, $mode, $naive, $kind)
				}
			},
			rust: |auts| rust_decision(&auts[0], &auts[1], $mode, $naive, $kind, $inclusion),
		}
	};
}

macro_rules! decision_mode_specs {
	($specs:ident, $operation:literal, $inclusion:literal, $mode:expr, $mode_suffix:literal, $prepare:expr) => {
		$specs.extend([
			decision_spec!(
				concat!("nft_", $operation, $mode_suffix),
				$inclusion,
				$mode,
				false,
				0,
				$prepare
			),
			decision_spec!(
				concat!("nft_", $operation, $mode_suffix, "_naive"),
				$inclusion,
				$mode,
				true,
				0,
				$prepare
			),
			decision_spec!(
				concat!("nft_", $operation, "_unused", $mode_suffix),
				$inclusion,
				$mode,
				false,
				1,
				$prepare
			),
			decision_spec!(
				concat!("nft_", $operation, "_unused", $mode_suffix, "_naive"),
				$inclusion,
				$mode,
				true,
				1,
				$prepare
			),
			decision_spec!(
				concat!("nft_", $operation, "_subset", $mode_suffix),
				$inclusion,
				$mode,
				false,
				2,
				$prepare
			),
			decision_spec!(
				concat!("nft_", $operation, "_subset", $mode_suffix, "_naive"),
				$inclusion,
				$mode,
				true,
				2,
				$prepare
			),
		]);
	};
}

fn rust_alphabet_mutations() -> String {
	let mut out = String::new();
	rust_enum_mutations(&mut out);
	rust_named_mutations(&mut out);
	rust_level_mutations(&mut out);
	out
}

fn rust_enum_mutations(out: &mut String) {
	writeln!(
		out,
		"{} {} {} {}",
		quote_symbol_name(""),
		quote_symbol_name("a b"),
		quote_symbol_name("a\u{000b}b"),
		quote_symbol_name("plain")
	)
	.unwrap();
	let mut finite = EnumAlphabet::new([4, 2, 4]);
	writeln!(out, "{}", finite.next_value()).unwrap();
	finite.add_new_symbol(7);
	writeln!(
		out,
		"{} {} {}",
		finite.next_value(),
		finite.get_complement(&[2, 7])[0],
		finite.reverse_translate_symbol(4).unwrap()
	)
	.unwrap();
	finite.erase(7);
	writeln!(out, "{}", finite.next_value()).unwrap();
	finite.clear();
	writeln!(
		out,
		"{} {}",
		u8::from(finite.is_empty()),
		finite.next_value()
	)
	.unwrap();
	finite.update_next_symbol_value(7);
	writeln!(
		out,
		"{} {} {}",
		u8::from(finite.erase(7)),
		finite.next_value(),
		EnumAlphabet::new([2]).get_complement(&[2, 0, 1]).len()
	)
	.unwrap();
}

fn rust_named_mutations(out: &mut String) {
	let mut named = OnTheFlyAlphabet::new(3);
	named.add_new_symbol("first").unwrap();
	named.add_new_symbol_with_value("alias", 3).unwrap();
	named.add_new_symbol_with_value("last", 5).unwrap();
	writeln!(
		out,
		"{} {}",
		named.reverse_translate_symbol(3).unwrap(),
		named.get_complement(&[3])[0]
	)
	.unwrap();
	named.erase_symbol(3);
	writeln!(
		out,
		"{} {}",
		named.reverse_translate_symbol(3).unwrap(),
		named.next_value()
	)
	.unwrap();
	named.erase_symbol(3);
	named.erase_symbol(5);
	writeln!(out, "{} {}", named.next_value(), Alphabet::OnTheFly(named)).unwrap();
	let mut source = Nft::with_states(2, 2);
	source.aut.add_transition(0, 7, 1);
	let mut created = create_alphabet([&source]);
	writeln!(
		out,
		"{} {}",
		created.reverse_translate_symbol(7).unwrap(),
		u8::from(created.erase_symbol(7))
	)
	.unwrap();
}

fn rust_level_mutations(out: &mut String) {
	let zero = share(Alphabet::OnTheFly(OnTheFlyAlphabet::new(0)));
	zero.lock().unwrap().translate_symb("zero").unwrap();
	let other = share(Alphabet::Enum(EnumAlphabet::new([2])));
	let mut levels = AlphabetLevels::multi_level(vec![Some(zero), None, Some(other)]);
	writeln!(
		out,
		"{} {} {}",
		u8::from(levels.is_empty(None).unwrap()),
		levels.reverse_translate_symbol(0, Some(0)).unwrap(),
		levels.get_complement(&[], Some(2)).unwrap()[0]
	)
	.unwrap();
	levels.set_global_mode(2).unwrap();
	levels.clear(None).unwrap();
	writeln!(
		out,
		"{} {}",
		levels.num_slots(),
		u8::from(levels.is_empty(None).unwrap())
	)
	.unwrap();
	levels.set_multi_level_mode();
	writeln!(out, "{}", levels.for_level(Some(1)).unwrap_err()).unwrap();
	let mut empty_global = AlphabetLevels::multi_level(Vec::new());
	empty_global.set_global_mode(0).unwrap();
	writeln!(out, "{}", empty_global.for_level(None).unwrap_err()).unwrap();
}

pub(super) fn specs() -> Vec<NftSpec> {
	let mut specs = basic_specs();
	add_decision_specs(&mut specs);
	specs
}

fn basic_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_alphabet_mutations",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				// SAFETY: the glue returns an owning string.
				let text = unsafe { mcb_nft_alphabet_mutations() };
				CppOut::Text(Ok(CppText::from_raw(text).expect("libmata threw")))
			},
			rust: |_| RustOut::Text(Ok(rust_alphabet_mutations())),
		},
		NftSpec {
			name: "nft_encode_word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: both pointers are live; the returned buffer is owned.
				let words = unsafe { mcb_nft_encode_word(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let mut alphabet = OnTheFlyAlphabet::new(0);
				let mut names = Vec::new();
				for symbol in ordinary_used(&auts[0]) {
					let name = name_of(symbol);
					alphabet.translate_symb(&name).expect("free symbol");
					names.push(name);
				}
				names.extend([name_of(EPSILON), name_of(DONT_CARE)]);
				let run = encode_word(&Alphabet::OnTheFly(alphabet), &names).expect("known names");
				RustOut::Words(run.word)
			},
		},
		NftSpec {
			name: "nft_alphabet_add_transition_named",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_named(&auts[0], false),
			rust: |auts| RustOut::Nft(rust_named(&auts[0], false)),
		},
		NftSpec {
			name: "nft_alphabet_add_transition_named_explicit",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_named(&auts[0], true),
			rust: |auts| RustOut::Nft(rust_named(&auts[0], true)),
		},
		NftSpec {
			name: "nft_alphabet_symbols_to_work_with",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_words(&auts[0]),
			rust: |auts| rust_words(&auts[0]),
		},
		NftSpec {
			name: "nft_alphabet_create",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_created(&auts[0], &auts[1]),
			rust: |auts| {
				let mut out = Vec::new();
				push_symbols(
					&mut out,
					&create_alphabet([&auts[0], &auts[1]]).get_alphabet_symbols(),
				);
				RustOut::Words(out)
			},
		},
	]
}

fn add_decision_specs(specs: &mut Vec<NftSpec>) {
	const EQUAL_LEVELS: &[&str] = &[REQUIRE_EQUAL_LEVELS];
	const FLAT_EQUAL_LEVELS: &[&str] = &[REQUIRE_EQUAL_LEVELS, "skip_jumps"];
	decision_mode_specs!(
		specs,
		"is_included",
		true,
		JumpMode::RepeatSymbol,
		"",
		EQUAL_LEVELS
	);
	decision_mode_specs!(
		specs,
		"is_included",
		true,
		JumpMode::AppendDontCares,
		"_adc",
		EQUAL_LEVELS
	);
	decision_mode_specs!(
		specs,
		"is_included",
		true,
		JumpMode::NoJump,
		"_no_jump",
		FLAT_EQUAL_LEVELS
	);
	decision_mode_specs!(
		specs,
		"are_equivalent",
		false,
		JumpMode::RepeatSymbol,
		"",
		EQUAL_LEVELS
	);
	decision_mode_specs!(
		specs,
		"are_equivalent",
		false,
		JumpMode::AppendDontCares,
		"_adc",
		EQUAL_LEVELS
	);
	decision_mode_specs!(
		specs,
		"are_equivalent",
		false,
		JumpMode::NoJump,
		"_no_jump",
		FLAT_EQUAL_LEVELS
	);
}

#[cfg(test)]
mod tests {
	use super::*;

	fn fixture() -> Nft {
		// A jump on level 0, a one-level transition on level 1, an unused symbol and a wildcard.
		let mut aut = Nft::with_states(3, 2);
		aut.levels.levels = vec![0, 1, 0];
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.aut.add_transition(0, 3, 2);
		aut.aut.add_transition(0, DONT_CARE, 1);
		aut.aut.add_transition(1, 7, 2);
		aut.aut.add_transition(2, EPSILON, 0);
		aut
	}

	fn wildcard_only() -> Nft {
		let mut aut = Nft::with_states(2, 2);
		aut.levels.levels = vec![0, 1];
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.aut.add_transition(0, DONT_CARE, 1);
		aut.aut.add_transition(1, DONT_CARE, 0);
		aut
	}

	/// (a, EPSILON) and (EPSILON, a): the flat words differ, but epsilon removal equates them.
	fn epsilon_pair() -> (Nft, Nft) {
		let pair = |first, second| {
			let mut aut = Nft::with_states(2, 2);
			aut.levels.levels = vec![0, 1];
			aut.aut.initial.insert(0);
			aut.aut.final_.insert(0);
			aut.aut.add_transition(0, first, 1);
			aut.aut.add_transition(1, second, 0);
			aut
		};
		(pair(0, EPSILON), pair(EPSILON, 0))
	}

	#[test]
	fn named_fixtures_agree() {
		for spec in specs().into_iter().filter(|spec| spec.arity == 1) {
			for aut in [fixture(), wildcard_only()] {
				crate::ops::check_nft_fixture(spec, &aut);
			}
		}
	}

	#[test]
	fn decision_fixtures_agree() {
		let smaller = fixture();
		let mut bigger = fixture();
		bigger.aut.add_transition(1, DONT_CARE, 2);
		let (epsilon_lhs, epsilon_rhs) = epsilon_pair();
		for spec in specs().into_iter().filter(|spec| spec.arity == 2) {
			for auts in [
				vec![smaller.clone(), bigger.clone()],
				vec![smaller.clone(), smaller.clone()],
				vec![bigger.clone(), smaller.clone()],
				vec![wildcard_only(), wildcard_only()],
				vec![epsilon_lhs.clone(), epsilon_rhs.clone()],
				vec![epsilon_rhs.clone(), epsilon_lhs.clone()],
			] {
				let mut cpp: Vec<CppNft> = auts
					.iter()
					.map(|aut| {
						CppNft::from_flat(&mata_core::flat::encode_nft(aut)).expect("valid fixture")
					})
					.collect();
				let mut rust = auts;
				let cpp_canon = crate::canon_cpp((spec.cpp)(&mut cpp), &cpp, &rust);
				let rust_canon = crate::canon_rust((spec.rust)(&mut rust), &rust);
				assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
			}
		}
	}
}
