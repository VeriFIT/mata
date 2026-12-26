use mata_core::ops::inclusion::used_symbols;
use mata_core::ops::nft_alphabet::{
	Alphabet, AlphabetError, AlphabetLevels, EnumAlphabet, OnTheFlyAlphabet, share,
};
use mata_core::{DONT_CARE, Delta, Nft, Symbol};

use super::{CppOut, NftSpec, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppNft, CppText, RawNfa, RawNft, RawText};

unsafe extern "C" {
	fn mcb_print_to_dot(
		aut: *const RawNfa,
		decode_ascii_chars: i32,
		use_intervals: i32,
		max_label_length: i32,
	) -> *mut RawText;
	fn mcb_print_to_mata(aut: *const RawNfa) -> *mut RawText;
	fn mcb_print_to_dot_alphabet(
		aut: *const RawNfa,
		kind: i32,
		decode_ascii_chars: i32,
		use_intervals: i32,
		max_label_length: i32,
		failed: *mut i32,
	) -> *mut RawText;
	fn mcb_print_to_mata_alphabet(aut: *const RawNfa, kind: i32, failed: *mut i32) -> *mut RawText;
	fn mcb_nft_print_to_dot(
		aut: *const RawNft,
		decode_ascii_chars: i32,
		use_intervals: i32,
		max_label_length: i32,
	) -> *mut RawText;
	fn mcb_nft_print_to_mata(aut: *const RawNft) -> *mut RawText;
	fn mcb_nft_print_to_dot_alphabet(
		aut: *const RawNft,
		kind: i32,
		decode_ascii_chars: i32,
		use_intervals: i32,
		max_label_length: i32,
		failed: *mut i32,
	) -> *mut RawText;
	fn mcb_nft_print_to_mata_alphabet(
		aut: *const RawNft,
		kind: i32,
		failed: *mut i32,
	) -> *mut RawText;
}

fn cpp_text(raw: *mut RawText, failed: i32) -> CppOut {
	let text = CppText::from_raw(raw).expect("libmata returned no text");
	CppOut::Text(if failed == 0 { Ok(text) } else { Err(text) })
}

fn rust_text(result: Result<String, AlphabetError>) -> RustOut {
	RustOut::Text(result.map_err(|error| error.to_string()))
}

fn dot(
	aut: &CppNfa,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> CppOut {
	// SAFETY: `aut` is alive.
	CppOut::Text(Ok(CppText::from_raw(unsafe {
		mcb_print_to_dot(
			aut.as_ptr(),
			i32::from(decode_ascii_chars),
			i32::from(use_intervals),
			max_label_length,
		)
	})
	.expect("libmata threw")))
}

/// A DOT printing with the options `decode_ascii_chars`, `use_intervals`, `max_label_length`.
macro_rules! dot_spec {
	($name:literal, $ascii:literal, $intervals:literal, $max:literal) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| dot(&auts[0], $ascii, $intervals, $max),
			rust: |auts| RustOut::Text(Ok(auts[0].print_to_dot($ascii, $intervals, $max))),
		}
	};
}

fn ordinary_used(delta: &Delta) -> Vec<Symbol> {
	let mut symbols = used_symbols(delta);
	symbols.retain(|&symbol| symbol < DONT_CARE);
	symbols
}

/// Names shared verbatim with `name_of` in `cpp/ops/print.cc`.
fn name_of(symbol: Symbol) -> String {
	match symbol {
		0 => String::new(),
		1 => "foo bar".to_owned(),
		2 => "#".to_owned(),
		3 => "a|b".to_owned(),
		4 => "(x)".to_owned(),
		5 => "x\"y".to_owned(),
		6 => "@at".to_owned(),
		7 => "%p".to_owned(),
		8 => "!".to_owned(),
		9 => "&".to_owned(),
		10 => "|".to_owned(),
		11 => "a@b".to_owned(),
		12 => "a%b".to_owned(),
		13 => "q5".to_owned(),
		14 => "n5".to_owned(),
		15 => "trailing\\".to_owned(),
		16 => "back\\slash".to_owned(),
		17 => "line\nbreak".to_owned(),
		18 => "vertical\u{b}tab".to_owned(),
		_ => format!("s{symbol}"),
	}
}

fn make_alphabet(delta: &Delta) -> Alphabet {
	let mut alphabet = OnTheFlyAlphabet::new(0);
	for symbol in ordinary_used(delta) {
		alphabet
			.try_add_new_symbol(&name_of(symbol), symbol)
			.expect("unused name");
		alphabet.update_next_symbol_value(symbol);
	}
	Alphabet::OnTheFly(alphabet)
}

fn make_enum(delta: &Delta, complete: bool) -> EnumAlphabet {
	let mut symbols = ordinary_used(delta);
	if !complete && !symbols.is_empty() {
		symbols.pop();
	}
	EnumAlphabet::new(symbols)
}

fn alphabet_kind(delta: &Delta, kind: i32) -> Alphabet {
	match kind {
		0 => make_alphabet(delta),
		1 => Alphabet::Enum(make_enum(delta, true)),
		2 => Alphabet::Enum(make_enum(delta, false)),
		_ => Alphabet::Int,
	}
}

fn dot_alphabet(
	aut: &CppNfa,
	kind: i32,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> CppOut {
	let mut failed = 0;
	// SAFETY: `aut` and `failed` are live for the call; the returned string is owned.
	let text = unsafe {
		mcb_print_to_dot_alphabet(
			aut.as_ptr(),
			kind,
			i32::from(decode_ascii_chars),
			i32::from(use_intervals),
			max_label_length,
			&raw mut failed,
		)
	};
	cpp_text(text, failed)
}

fn rust_dot_alphabet(
	aut: &mata_core::Nfa,
	kind: i32,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> RustOut {
	let alphabet = alphabet_kind(&aut.delta, kind);
	rust_text(aut.print_to_dot_with_alphabet(
		&alphabet,
		decode_ascii_chars,
		use_intervals,
		max_label_length,
	))
}

macro_rules! dot_alphabet_spec {
	($name:literal, $kind:literal, $ascii:literal, $intervals:literal, $max:literal) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| dot_alphabet(&auts[0], $kind, $ascii, $intervals, $max),
			rust: |auts| rust_dot_alphabet(&auts[0], $kind, $ascii, $intervals, $max),
		}
	};
}

fn mata_alphabet(aut: &CppNfa, kind: i32) -> CppOut {
	let mut failed = 0;
	// SAFETY: `aut` and `failed` are live for the call; the returned string is owned.
	let text = unsafe { mcb_print_to_mata_alphabet(aut.as_ptr(), kind, &raw mut failed) };
	cpp_text(text, failed)
}

fn rust_mata_alphabet(aut: &mata_core::Nfa, kind: i32) -> RustOut {
	let alphabet = alphabet_kind(&aut.delta, kind);
	rust_text(aut.print_to_mata_with_alphabet(&alphabet))
}

macro_rules! mata_alphabet_spec {
	($name:literal, $kind:literal) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| mata_alphabet(&auts[0], $kind),
			rust: |auts| rust_mata_alphabet(&auts[0], $kind),
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		dot_spec!("print_to_dot", false, false, -1),
		dot_spec!("print_to_dot_ascii", true, false, -1),
		dot_spec!("print_to_dot_intervals", true, true, -1),
		dot_spec!("print_to_dot_truncated", false, true, 8),
		dot_spec!("print_to_dot_unlabelled", false, false, 0),
		OpSpec {
			name: "print_to_mata",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: `auts[0]` is alive.
				let text = unsafe { mcb_print_to_mata(auts[0].as_ptr()) };
				CppOut::Text(Ok(CppText::from_raw(text).expect("libmata threw")))
			},
			rust: |auts| RustOut::Text(Ok(auts[0].print_to_mata())),
		},
		dot_alphabet_spec!("print_to_dot_alphabet", 0, false, false, -1),
		dot_alphabet_spec!("print_to_dot_alphabet_ascii", 0, true, false, -1),
		dot_alphabet_spec!("print_to_dot_alphabet_intervals", 0, false, true, -1),
		dot_alphabet_spec!("print_to_dot_alphabet_truncated", 0, false, false, 8),
		dot_alphabet_spec!("print_to_dot_enum_alphabet", 1, false, false, -1),
		dot_alphabet_spec!("print_to_dot_int_alphabet", 3, false, true, -1),
		dot_alphabet_spec!("print_to_dot_unknown_symbol", 2, false, false, -1),
		mata_alphabet_spec!("print_to_mata_alphabet", 0),
		mata_alphabet_spec!("print_to_mata_enum_alphabet", 1),
		mata_alphabet_spec!("print_to_mata_int_alphabet", 3),
		mata_alphabet_spec!("print_to_mata_unknown_symbol", 2),
	]
}

fn nft_dot(
	aut: &CppNft,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> CppOut {
	// SAFETY: `aut` is alive.
	CppOut::Text(Ok(CppText::from_raw(unsafe {
		mcb_nft_print_to_dot(
			aut.as_ptr(),
			i32::from(decode_ascii_chars),
			i32::from(use_intervals),
			max_label_length,
		)
	})
	.expect("libmata threw")))
}

macro_rules! nft_dot_spec {
	($name:literal, $ascii:literal, $intervals:literal, $max:literal) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| nft_dot(&auts[0], $ascii, $intervals, $max),
			rust: |auts| RustOut::Text(Ok(auts[0].print_to_dot($ascii, $intervals, $max))),
		}
	};
}

/// As `make_levels` in `cpp/ops/print.cc`: level 1 has its own alphabet, all other levels share one.
fn make_levels(aut: &Nft) -> AlphabetLevels {
	let mut outer = OnTheFlyAlphabet::new(0);
	let mut middle = OnTheFlyAlphabet::new(5);
	for symbol in ordinary_used(&aut.aut.delta) {
		outer
			.try_add_new_symbol(&name_of(symbol), symbol)
			.expect("unused name");
		outer.update_next_symbol_value(symbol);
	}
	outer.translate_symb("unused0").expect("free symbol");
	outer.translate_symb("unused1").expect("free symbol");
	for symbol in ordinary_used(&aut.aut.delta) {
		middle
			.try_add_new_symbol(&name_of(symbol), symbol)
			.expect("unused name");
		middle.update_next_symbol_value(symbol);
	}
	let outer = share(Alphabet::OnTheFly(outer));
	let middle = share(Alphabet::OnTheFly(middle));
	let slots = (0..aut.levels.num_levels as u32)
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

fn nft_dot_alphabet(
	aut: &CppNft,
	kind: i32,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> CppOut {
	let mut failed = 0;
	// SAFETY: `aut` and `failed` are live for the call; the returned string is owned.
	let text = unsafe {
		mcb_nft_print_to_dot_alphabet(
			aut.as_ptr(),
			kind,
			i32::from(decode_ascii_chars),
			i32::from(use_intervals),
			max_label_length,
			&raw mut failed,
		)
	};
	cpp_text(text, failed)
}

fn rust_nft_dot_alphabet(
	aut: &Nft,
	kind: i32,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> RustOut {
	let alphabets = make_levels(aut);
	let explicit = match kind {
		1..=3 => Some(alphabet_kind(&aut.aut.delta, kind - 1)),
		4 => Some(Alphabet::Int),
		_ => None,
	};
	rust_text(aut.print_to_dot_with_alphabets(
		Some(&alphabets),
		explicit.as_ref(),
		decode_ascii_chars,
		use_intervals,
		max_label_length,
	))
}

macro_rules! nft_dot_alphabet_spec {
	($name:literal, $kind:literal, $ascii:literal, $intervals:literal, $max:literal) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| nft_dot_alphabet(&auts[0], $kind, $ascii, $intervals, $max),
			rust: |auts| rust_nft_dot_alphabet(&auts[0], $kind, $ascii, $intervals, $max),
		}
	};
}

fn nft_mata_alphabet(aut: &CppNft, kind: i32) -> CppOut {
	let mut failed = 0;
	// SAFETY: `aut` and `failed` are live for the call; the returned string is owned.
	let text = unsafe { mcb_nft_print_to_mata_alphabet(aut.as_ptr(), kind, &raw mut failed) };
	cpp_text(text, failed)
}

fn rust_nft_mata_alphabet(aut: &Nft, kind: i32) -> RustOut {
	let alphabets = if kind == 0 {
		make_levels(aut)
	} else {
		let alphabet = match kind {
			1 => Alphabet::Enum(make_enum(&aut.aut.delta, true)),
			2 => Alphabet::Enum(make_enum(&aut.aut.delta, false)),
			_ => Alphabet::Int,
		};
		AlphabetLevels::global(share(alphabet))
	};
	rust_text(aut.print_to_mata_with_alphabets(&alphabets))
}

macro_rules! nft_mata_alphabet_spec {
	($name:literal, $kind:literal) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| nft_mata_alphabet(&auts[0], $kind),
			rust: |auts| rust_nft_mata_alphabet(&auts[0], $kind),
		}
	};
}

pub(super) fn nft_specs() -> Vec<NftSpec> {
	vec![
		nft_dot_spec!("nft_print_to_dot", false, false, -1),
		nft_dot_spec!("nft_print_to_dot_ascii", true, false, -1),
		nft_dot_spec!("nft_print_to_dot_intervals", true, true, -1),
		nft_dot_spec!("nft_print_to_dot_truncated", false, true, 8),
		nft_dot_spec!("nft_print_to_dot_unlabelled", false, false, 0),
		NftSpec {
			name: "nft_print_to_mata",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: `auts[0]` is alive.
				let text = unsafe { mcb_nft_print_to_mata(auts[0].as_ptr()) };
				CppOut::Text(Ok(CppText::from_raw(text).expect("libmata threw")))
			},
			rust: |auts| RustOut::Text(Ok(auts[0].print_to_mata())),
		},
		nft_dot_alphabet_spec!("nft_print_to_dot_alphabets", 0, false, false, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_alphabets_ascii", 0, true, false, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_alphabets_intervals", 0, false, true, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_alphabets_truncated", 0, false, false, 8),
		nft_dot_alphabet_spec!("nft_print_to_dot_explicit_alphabet", 1, false, false, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_explicit_enum", 2, false, true, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_explicit_int", 4, false, true, -1),
		nft_dot_alphabet_spec!("nft_print_to_dot_unknown_symbol", 3, false, false, -1),
		nft_mata_alphabet_spec!("nft_print_to_mata_alphabets", 0),
		nft_mata_alphabet_spec!("nft_print_to_mata_global_enum", 1),
		nft_mata_alphabet_spec!("nft_print_to_mata_global_int", 3),
		nft_mata_alphabet_spec!("nft_print_to_mata_unknown_symbol", 2),
	]
}

#[cfg(test)]
mod tests {
	use mata_core::{EPSILON, Nfa};

	use super::*;

	fn check_nfa_fixture(spec: OpSpec, aut: &Nfa) {
		let mut cpp =
			vec![CppNfa::from_flat(&mata_core::flat::encode(aut)).expect("valid fixture")];
		let mut rust = vec![aut.clone()];
		let cpp_out = (spec.cpp)(&mut cpp);
		let cpp_canon = crate::canon_cpp(cpp_out, &cpp, &rust);
		let rust_out = (spec.rust)(&mut rust);
		let rust_canon = crate::canon_rust(rust_out, &rust);
		assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
	}

	fn nfa_fixture() -> Nfa {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(2);
		for symbol in 0..=18 {
			aut.add_transition(0, symbol, 1);
		}
		for symbol in 97..=99 {
			aut.add_transition(1, symbol, 2);
		}
		aut.add_transition(0, EPSILON, 2);
		aut
	}

	fn nft_fixture() -> Nft {
		let mut aut = Nft::with_states(6, 3);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(5);
		aut.levels.levels.copy_from_slice(&[0, 1, 2, 0, 1, 0]);
		for symbol in 0..=5 {
			aut.aut.add_transition(0, symbol, 1);
		}
		for symbol in 6..=11 {
			aut.aut.add_transition(1, symbol, 2);
		}
		for symbol in 12..=18 {
			aut.aut.add_transition(2, symbol, 3);
		}
		for symbol in 97..=99 {
			aut.aut.add_transition(3, symbol, 4);
		}
		aut.aut.add_transition(4, EPSILON, 5);
		aut.aut.add_transition(5, DONT_CARE, 0);
		aut
	}

	#[test]
	fn nfa_alphabet_output_matches_libmata() {
		for aut in [Nfa::new(), nfa_fixture()] {
			for spec in specs() {
				check_nfa_fixture(spec, &aut);
			}
		}
	}

	#[test]
	fn nft_alphabet_output_matches_libmata() {
		for aut in [Nft::new(3), nft_fixture()] {
			for spec in nft_specs() {
				crate::ops::check_nft_fixture(spec, &aut);
			}
		}
	}
}
