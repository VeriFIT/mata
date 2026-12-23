use std::ptr::NonNull;

use mata_core::Nft;
use mata_core::State;
use mata_core::ops::nft_reduce::{
	compute_relation, reduce_by_bisimulation_with_renaming, reduce_with_renaming,
};
use mata_core::ops::simulation::{BinaryRelation, SimulationRelation};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft, take_words};

#[repr(C)]
struct RawSimulation {
	_private: [u8; 0],
}

unsafe extern "C" {
	fn mcb_nft_compute_relation(aut: *const RawNft) -> *mut RawSimulation;
	fn mcb_nft_reduce_with_renaming(
		aut: *const RawNft,
		map: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNft;
	fn mcb_nft_reduce_bisimulation(
		aut: *const RawNft,
		once: bool,
		map: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNft;
	fn mcb_nft_simulation_free(relation: *mut RawSimulation);
	fn mcb_nft_simulation_to_words(relation: *const RawSimulation, len: *mut usize) -> *mut u32;
}

/// The owned libmata relation. Packing its rows is deferred until the check.
#[derive(Debug)]
pub(crate) struct CppSimulation(NonNull<RawSimulation>);

impl CppSimulation {
	pub(crate) fn words(&self) -> Vec<u32> {
		let mut len = 0;
		// SAFETY: the relation is live and the glue writes the length.
		let words = unsafe { mcb_nft_simulation_to_words(self.0.as_ptr(), &raw mut len) };
		take_words(words, len)
	}
}

impl Drop for CppSimulation {
	fn drop(&mut self) {
		// SAFETY: the pointer was allocated by the glue and is owned by this wrapper.
		unsafe { mcb_nft_simulation_free(self.0.as_ptr()) }
	}
}

pub(crate) fn simulation_words(relation: &BinaryRelation) -> Vec<u32> {
	let size = relation.size();
	let mut words = Vec::with_capacity(1 + size * size.div_ceil(32));
	words.push(size as u32);
	for row in 0..size {
		for start in (0..size).step_by(32) {
			let mut word = 0;
			for col in start..(start + 32).min(size) {
				word |= u32::from(relation.get(row, col)) << (col - start);
			}
			words.push(word);
		}
	}
	words
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_compute_relation",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the NFT is live and the returned pointer is owned.
				let raw = unsafe { mcb_nft_compute_relation(auts[0].as_ptr()) };
				CppOut::Simulation(CppSimulation(NonNull::new(raw).expect("libmata threw")))
			},
			rust: |auts| RustOut::Simulation(compute_relation(&auts[0])),
		},
		NftSpec {
			name: "nft_reduce_with_renaming",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let (mut words, mut len) = (std::ptr::null_mut(), 0);
				// SAFETY: the input is live and the glue writes the owned result and dense map.
				let raw = unsafe {
					mcb_nft_reduce_with_renaming(auts[0].as_ptr(), &raw mut words, &raw mut len)
				};
				CppOut::NftWithMap(Some(CppNft::from_raw(raw)), take_words(words, len))
			},
			rust: |auts| {
				let num_states = auts[0].num_states() as State;
				let (aut, renaming) = reduce_with_renaming(&auts[0]);
				let words = (0..num_states)
					.map(|state| renaming.get(state).unwrap_or(State::MAX))
					.collect();
				RustOut::NftWithMap(Some(aut), words)
			},
		},
		NftSpec {
			name: "nft_reduce_bisimulation",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_bisimulation,
			rust: rust_bisimulation,
		},
		NftSpec {
			name: "nft_reduce_bisimulation_once",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_bisimulation_once,
			rust: rust_bisimulation_once,
		},
	]
}

/// The libmata bisimulation reduction, `once` selecting `"bisimulation-once"`.
fn cpp_bisimulation_with(auts: &mut [CppNft], once: bool) -> CppOut {
	let (mut words, mut len) = (std::ptr::null_mut(), 0);
	// SAFETY: the input is live and the glue writes the owned result and dense map.
	let raw = unsafe {
		mcb_nft_reduce_bisimulation(auts[0].as_ptr(), once, &raw mut words, &raw mut len)
	};
	CppOut::NftWithMap(Some(CppNft::from_raw(raw)), take_words(words, len))
}

fn cpp_bisimulation(auts: &mut [CppNft]) -> CppOut {
	cpp_bisimulation_with(auts, false)
}

fn cpp_bisimulation_once(auts: &mut [CppNft]) -> CppOut {
	cpp_bisimulation_with(auts, true)
}

/// The mata-core bisimulation reduction with the state map, exactly as libmata reports it.
fn rust_bisimulation_with(auts: &mut [Nft], max_directions: usize) -> RustOut {
	let num_states = auts[0].num_states() as State;
	let (aut, renaming) = reduce_by_bisimulation_with_renaming(&auts[0], max_directions);
	let words = (0..num_states)
		.map(|state| renaming.get(state).unwrap_or(State::MAX))
		.collect();
	RustOut::NftWithMap(Some(aut), words)
}

fn rust_bisimulation(auts: &mut [Nft]) -> RustOut {
	rust_bisimulation_with(auts, usize::MAX)
}

fn rust_bisimulation_once(auts: &mut [Nft]) -> RustOut {
	rust_bisimulation_with(auts, 2)
}
