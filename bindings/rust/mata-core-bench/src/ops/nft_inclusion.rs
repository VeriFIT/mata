use mata_core::ops::inclusion::used_symbols;
use mata_core::ops::nft_complement::{
	is_universal, is_universal_naive, is_universal_naive_with_witness, letters_of,
};
use mata_core::ops::nft_inclusion::{
	is_included, is_included_naive, is_included_naive_with_witness, is_included_unwound,
	is_included_unwound_with_witness, is_included_with_witness,
};
use mata_core::ops::nft_word::{is_in_lang, mk_level_word_from_word};
use mata_core::{DONT_CARE, JumpMode, Nft, Word};

use super::{CppOut, NftSpec, REQUIRE_EQUAL_LEVELS, RustOut};
use crate::cpp::{CppNft, RawNft, take_words};

unsafe extern "C" {
	fn mcb_nft_is_included_unwound(lhs: *const RawNft, rhs: *const RawNft, mode: u8) -> i32;
	fn mcb_nft_is_included_unwound_witness(
		lhs: *const RawNft,
		rhs: *const RawNft,
		mode: u8,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nft_is_included_witness(
		lhs: *const RawNft,
		rhs: *const RawNft,
		mode: u8,
		included: *mut bool,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nft_is_included_naive(
		lhs: *const RawNft,
		rhs: *const RawNft,
		adc: bool,
		included: *mut bool,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nft_is_universal_naive(
		aut: *const RawNft,
		universal: *mut bool,
		len: *mut usize,
	) -> *mut u32;
}

/// The decision and its counterexample; queries are inclusion, unary self-inclusion, or universality.
#[derive(Debug)]
pub(crate) struct NftAnswer {
	pub(crate) answer: bool,
	word: Option<Word>,
	jump_mode: JumpMode,
	witness_requested: bool,
	unary_inclusion: bool,
}

impl NftAnswer {
	pub(crate) fn new(answer: bool, word: Option<Word>, jump_mode: JumpMode) -> Self {
		Self {
			answer,
			word,
			jump_mode,
			witness_requested: false,
			unary_inclusion: false,
		}
	}

	pub(crate) fn new_unary_inclusion(answer: bool, jump_mode: JumpMode) -> Self {
		Self {
			answer,
			word: None,
			jump_mode,
			witness_requested: false,
			unary_inclusion: true,
		}
	}

	pub(crate) fn with_witness(answer: bool, word: Option<Word>, jump_mode: JumpMode) -> Self {
		Self {
			answer,
			word,
			jump_mode,
			witness_requested: true,
			unary_inclusion: false,
		}
	}

	/// Returns separate verdicts for tuple membership (EPSILON can be skipped), flat membership
	/// (EPSILON is literal), and agreement with the boolean decision. Antichains is the reference without
	/// EPSILON; the separate naive boolean query is the reference where antichains mishandles EPSILON.
	pub(crate) fn validate(&self, lhs: &Nft, rhs: Option<&Nft>) -> (bool, bool, bool) {
		let rhs = if self.unary_inclusion { Some(lhs) } else { rhs };
		let has_epsilon = |nft: &Nft| {
			nft.aut.delta.posts().iter().any(|post| {
				post.last()
					.is_some_and(|entry| entry.symbol == mata_core::EPSILON)
			})
		};
		let epsilon = has_epsilon(lhs) || rhs.is_some_and(has_epsilon);
		let reference = if let Some(rhs) = rhs {
			if epsilon {
				is_included_naive(lhs, rhs, self.jump_mode).expect("valid levels")
			} else {
				is_included(lhs, rhs, self.jump_mode).expect("valid levels")
			}
		} else {
			let alphabet = used_symbols(&lhs.aut.delta);
			if epsilon {
				is_universal_naive(lhs, &alphabet).expect("valid levels")
			} else {
				is_universal(lhs, &alphabet).expect("valid levels")
			}
		};
		let semantic_valid = self.answer == reference;
		if !self.witness_requested {
			return (true, true, semantic_valid);
		}
		let Some(word) = self.word.as_ref() else {
			return (self.answer, self.answer, semantic_valid);
		};
		if self.answer {
			return (false, false, semantic_valid);
		}
		let Ok(words) = mk_level_word_from_word(lhs, word) else {
			return (false, false, semantic_valid);
		};
		let accepts_flat = |aut: &Nft, symbols: &[u32]| {
			aut.to_nfa_update_copy(symbols, self.jump_mode)
				.expect("valid levels")
				.is_in_lang(word, false)
		};
		let accepts =
			|aut: &Nft| is_in_lang(aut, &words, self.jump_mode).expect("one word per tape");
		if let Some(rhs) = rhs {
			let tuple = accepts(lhs) && !accepts(rhs);
			let mut symbols = used_symbols(&lhs.aut.delta);
			symbols.extend(used_symbols(&rhs.aut.delta));
			let wildcard = symbols.contains(&DONT_CARE);
			symbols.retain(|&symbol| symbol < DONT_CARE);
			symbols.sort_unstable();
			symbols.dedup();
			if symbols.is_empty() && wildcard {
				symbols.push(DONT_CARE);
			}
			(
				tuple,
				accepts_flat(lhs, &symbols) && !accepts_flat(rhs, &symbols),
				semantic_valid,
			)
		} else {
			let alphabet = letters_of(&used_symbols(&lhs.aut.delta));
			let over_alphabet = word
				.iter()
				.all(|symbol| alphabet.binary_search(symbol).is_ok());
			(
				over_alphabet && !accepts(lhs),
				over_alphabet && !accepts_flat(lhs, &alphabet),
				semantic_valid,
			)
		}
	}
}

fn cpp_included(lhs: &CppNft, rhs: &CppNft, jump_mode: JumpMode) -> CppOut {
	let mut answer = false;
	let mut len = 0;
	// SAFETY: both NFTs are live and the glue writes the decision and the word length.
	let raw = unsafe {
		mcb_nft_is_included_naive(
			lhs.as_ptr(),
			rhs.as_ptr(),
			jump_mode == JumpMode::AppendDontCares,
			&raw mut answer,
			&raw mut len,
		)
	};
	let word = take_words(raw, len);
	CppOut::NftAnswer(NftAnswer::with_witness(
		answer,
		(!answer).then_some(word),
		jump_mode,
	))
}

fn rust_included(lhs: &Nft, rhs: &Nft, jump_mode: JumpMode) -> RustOut {
	let (answer, witness) =
		is_included_naive_with_witness(lhs, rhs, jump_mode).expect("valid levels");
	RustOut::NftAnswer(NftAnswer::with_witness(
		answer,
		witness.map(|run| run.word),
		jump_mode,
	))
}

fn cpp_antichain(lhs: &CppNft, rhs: &CppNft, jump_mode: JumpMode) -> CppOut {
	let mut answer = false;
	let mut len = 0;
	// SAFETY: both NFTs are live and the glue writes the decision and the word length.
	let raw = unsafe {
		mcb_nft_is_included_witness(
			lhs.as_ptr(),
			rhs.as_ptr(),
			mode_code(jump_mode),
			&raw mut answer,
			&raw mut len,
		)
	};
	let word = take_words(raw, len);
	CppOut::NftAnswer(NftAnswer::with_witness(
		answer,
		(!answer).then_some(word),
		jump_mode,
	))
}

fn rust_antichain(lhs: &Nft, rhs: &Nft, jump_mode: JumpMode) -> RustOut {
	let (answer, witness) = is_included_with_witness(lhs, rhs, jump_mode).expect("valid levels");
	RustOut::NftAnswer(NftAnswer::with_witness(
		answer,
		witness.map(|run| run.word),
		jump_mode,
	))
}

fn mode_code(mode: JumpMode) -> u8 {
	match mode {
		JumpMode::RepeatSymbol => 0,
		JumpMode::AppendDontCares => 1,
		JumpMode::NoJump => 2,
	}
}

fn cpp_unwound(auts: &mut [CppNft], mode: JumpMode, witness: bool) -> CppOut {
	if witness {
		let mut len = 0;
		// SAFETY: both NFTs are live and the glue returns an owned word array.
		let words = unsafe {
			mcb_nft_is_included_unwound_witness(
				auts[0].as_ptr(),
				auts[1].as_ptr(),
				mode_code(mode),
				&raw mut len,
			)
		};
		CppOut::Words(take_words(words, len))
	} else {
		// SAFETY: both NFTs are live for the call.
		let status = unsafe {
			mcb_nft_is_included_unwound(auts[0].as_ptr(), auts[1].as_ptr(), mode_code(mode))
		};
		assert!(status >= 0, "libmata threw");
		CppOut::Bool(status == 1)
	}
}

fn rust_unwound(auts: &mut [Nft], mode: JumpMode, witness: bool) -> RustOut {
	if witness {
		let (included, witness) =
			is_included_unwound_with_witness(&auts[0], &auts[1], mode).expect("valid levels");
		let mut words = vec![u32::from(included)];
		if let Some(run) = &witness {
			words.extend(&run.word);
		}
		words.push(u32::MAX);
		if let Some(run) = witness {
			words.extend(run.path);
		}
		RustOut::Words(words)
	} else {
		RustOut::Bool(is_included_unwound(&auts[0], &auts[1], mode).expect("valid levels"))
	}
}

macro_rules! unwound_spec {
	($name:literal, $mode:expr, $witness:expr, $prepare:expr) => {
		NftSpec {
			name: $name,
			arity: 2,
			mutates: false,
			prepare: $prepare,
			cpp: |auts| cpp_unwound(auts, $mode, $witness),
			rust: |auts| rust_unwound(auts, $mode, $witness),
		}
	};
}

fn unwound_specs() -> Vec<NftSpec> {
	const EQUAL_LEVELS: &[&str] = &[REQUIRE_EQUAL_LEVELS];
	const FLAT_EQUAL_LEVELS: &[&str] = &[REQUIRE_EQUAL_LEVELS, "skip_jumps"];
	vec![
		unwound_spec!(
			"nft_is_included_unwound",
			JumpMode::RepeatSymbol,
			false,
			EQUAL_LEVELS
		),
		unwound_spec!(
			"nft_is_included_unwound_adc",
			JumpMode::AppendDontCares,
			false,
			EQUAL_LEVELS
		),
		unwound_spec!(
			"nft_is_included_unwound_no_jump",
			JumpMode::NoJump,
			false,
			FLAT_EQUAL_LEVELS
		),
		unwound_spec!(
			"nft_is_included_unwound_witness",
			JumpMode::RepeatSymbol,
			true,
			EQUAL_LEVELS
		),
		unwound_spec!(
			"nft_is_included_unwound_witness_adc",
			JumpMode::AppendDontCares,
			true,
			EQUAL_LEVELS
		),
		unwound_spec!(
			"nft_is_included_unwound_witness_no_jump",
			JumpMode::NoJump,
			true,
			FLAT_EQUAL_LEVELS
		),
	]
}

pub(super) fn specs() -> Vec<NftSpec> {
	let mut specs = vec![
		NftSpec {
			name: "nft_is_included_witness",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| cpp_antichain(&auts[0], &auts[1], JumpMode::RepeatSymbol),
			rust: |auts| rust_antichain(&auts[0], &auts[1], JumpMode::RepeatSymbol),
		},
		NftSpec {
			name: "nft_is_included_witness_adc",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| cpp_antichain(&auts[0], &auts[1], JumpMode::AppendDontCares),
			rust: |auts| rust_antichain(&auts[0], &auts[1], JumpMode::AppendDontCares),
		},
		NftSpec {
			name: "nft_is_included_naive",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| cpp_included(&auts[0], &auts[1], JumpMode::RepeatSymbol),
			rust: |auts| rust_included(&auts[0], &auts[1], JumpMode::RepeatSymbol),
		},
		NftSpec {
			name: "nft_is_included_naive_adc",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| cpp_included(&auts[0], &auts[1], JumpMode::AppendDontCares),
			rust: |auts| rust_included(&auts[0], &auts[1], JumpMode::AppendDontCares),
		},
		NftSpec {
			name: "nft_is_universal_naive",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut answer = false;
				let mut len = 0;
				// SAFETY: the NFT is live and the glue writes the decision and the word length.
				let raw = unsafe {
					mcb_nft_is_universal_naive(auts[0].as_ptr(), &raw mut answer, &raw mut len)
				};
				let word = take_words(raw, len);
				CppOut::NftAnswer(NftAnswer::with_witness(
					answer,
					(!answer).then_some(word),
					JumpMode::RepeatSymbol,
				))
			},
			rust: |auts| {
				let aut = &auts[0];
				let (answer, witness) =
					is_universal_naive_with_witness(aut, &used_symbols(&aut.aut.delta))
						.expect("valid levels");
				RustOut::NftAnswer(NftAnswer::with_witness(
					answer,
					witness.map(|run| run.word),
					JumpMode::RepeatSymbol,
				))
			},
		},
	];
	specs.extend(unwound_specs());
	specs
}

#[cfg(test)]
mod tests {
	use super::{JumpMode, Nft, NftAnswer};
	use mata_core::EPSILON;

	#[test]
	fn flat_counterexample_does_not_imply_a_tuple_counterexample() {
		let mut aut = Nft::with_states(2, 1);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(1);
		aut.aut.add_transition(0, EPSILON, 1);
		aut.aut.add_transition(1, 7, 1);
		let candidate = NftAnswer {
			answer: false,
			word: Some(vec![7]),
			jump_mode: JumpMode::RepeatSymbol,
			witness_requested: true,
			unary_inclusion: false,
		};
		assert_eq!(candidate.validate(&aut, None), (false, true, false));
	}
}
