use mata_core::ops::nft_chain;
use mata_core::ops::nft_chain::ChainMinimization;
use mata_core::{Nft, Symbol};

use super::{NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft};
use crate::ops::CppOut;

unsafe extern "C" {
	fn mcb_nft_compose_chain(auts: *const *mut RawNft, num_auts: usize) -> *mut RawNft;
	fn mcb_nft_compose_chain_auto(auts: *const *mut RawNft, num_auts: usize) -> *mut RawNft;
	fn mcb_nft_compose_chain_always(auts: *const *mut RawNft, num_auts: usize) -> *mut RawNft;
	fn mcb_nft_is_compose_chain_lang_empty(auts: *const *mut RawNft, num_auts: usize) -> i32;
	fn mcb_nft_apply_chain_literal(auts: *const *mut RawNft, num_auts: usize) -> *mut RawNft;
}

/// A glue operation on a whole chain, which it may move out of.
type ChainOp<T> = unsafe extern "C" fn(*const *mut RawNft, usize) -> T;

fn call<T>(op: ChainOp<T>, auts: &mut [CppNft]) -> T {
	let raw: Vec<*mut RawNft> = auts.iter_mut().map(CppNft::as_mut_ptr).collect();
	// SAFETY: every transducer is alive and borrowed mutably for the call, which reads `raw.len()` pointers.
	unsafe { op(raw.as_ptr(), raw.len()) }
}

/// The word the literal identity `literal` reads, as `mcb_nft_apply_chain_literal` finds it.
fn literal_word(literal: &Nft) -> Vec<Symbol> {
	let mut word = Vec::new();
	let Some(mut state) = literal.aut.initial.iter().next() else {
		return word;
	};
	let delta = &literal.aut.delta;
	for _ in 0..literal.num_states() {
		if literal.aut.final_.contains(state) {
			break;
		}
		let Some(edge) = delta.state_post(state).first() else {
			break;
		};
		word.push(edge.symbol);
		let Some(out) = delta.state_post(edge.targets.as_slice()[0]).first() else {
			break;
		};
		state = out.targets.as_slice()[0];
	}
	word
}

fn minimization_spec(
	name: &'static str,
	cpp: fn(&mut [CppNft]) -> CppOut,
	rust: fn(&mut [Nft]) -> RustOut,
) -> NftSpec {
	NftSpec {
		name,
		arity: 0,
		mutates: false,
		prepare: &[],
		cpp,
		rust,
	}
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_compose_chain",
			arity: 0,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(CppNft::from_raw(call(mcb_nft_compose_chain, auts))),
			rust: |auts| RustOut::Nft(nft_chain::compose_chain(auts).expect("a valid chain")),
		},
		minimization_spec(
			"nft_compose_chain_auto",
			|auts| CppOut::Nft(CppNft::from_raw(call(mcb_nft_compose_chain_auto, auts))),
			|auts| {
				RustOut::Nft(
					nft_chain::compose_chain_with_minimization(auts, ChainMinimization::Auto)
						.expect("a valid chain"),
				)
			},
		),
		minimization_spec(
			"nft_compose_chain_always",
			|auts| CppOut::Nft(CppNft::from_raw(call(mcb_nft_compose_chain_always, auts))),
			|auts| {
				RustOut::Nft(
					nft_chain::compose_chain_with_minimization(auts, ChainMinimization::Always)
						.expect("a valid chain"),
				)
			},
		),
		NftSpec {
			name: "nft_is_compose_chain_lang_empty",
			arity: 0,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let value = call(mcb_nft_is_compose_chain_lang_empty, auts);
				assert!(value >= 0, "libmata threw");
				CppOut::Bool(value == 1)
			},
			rust: |auts| {
				RustOut::Bool(nft_chain::is_compose_chain_lang_empty(auts).expect("a valid chain"))
			},
		},
		NftSpec {
			name: "nft_apply_chain_literal",
			arity: 0,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(CppNft::from_raw(call(mcb_nft_apply_chain_literal, auts))),
			rust: |auts| {
				let word = literal_word(&auts[0]);
				RustOut::Nft(nft_chain::apply_chain(&auts[1..], &word).expect("a valid chain"))
			},
		},
	]
}
