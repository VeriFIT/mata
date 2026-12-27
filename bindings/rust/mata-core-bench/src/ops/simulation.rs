use mata_core::ops::simulation::{self, BinaryRelation, SimulationRelation};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, RawNfa, nfa1, take_words};

unsafe extern "C" {
	fn mcb_reduce(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_fw_direct_simulation_bit_row(aut: *const RawNfa) -> u64;
	fn mcb_fw_direct_simulation(aut: *const RawNfa, hash: *mut u64) -> i32;
	fn mcb_identical_successor_classes(aut: *const RawNfa, len: *mut usize) -> *mut u32;
}

/// FNV-1a over the words of the rows, as `cpp/ops/simulation.cc` hashes libmata's rows.
fn fnv1a(rows: &[u64]) -> u64 {
	rows.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &word| {
		(hash ^ word).wrapping_mul(0x0100_0000_01b3)
	})
}

fn cpp_fw_direct_simulation_bit_row(aut: &CppNfa) -> u64 {
	// SAFETY: `aut` is alive.
	unsafe { mcb_fw_direct_simulation_bit_row(aut.as_ptr()) }
}

fn cpp_fw_direct_simulation(aut: &CppNfa) -> u64 {
	let mut hash = 0;
	// SAFETY: both `aut` and the hash output slot are alive.
	let status = unsafe { mcb_fw_direct_simulation(aut.as_ptr(), &raw mut hash) };
	assert_eq!(status, 0, "libmata threw");
	hash
}

fn hash_relation(relation: &BinaryRelation) -> u64 {
	let size = relation.size();
	let mut hash = 0xcbf2_9ce4_8422_2325u64;
	for r in 0..size {
		for start in (0..size).step_by(64) {
			let end = (start + 64).min(size);
			let mut word = 0;
			for c in start..end {
				word |= u64::from(relation.get(r, c)) << (c - start);
			}
			hash = (hash ^ word).wrapping_mul(0x0100_0000_01b3);
		}
	}
	hash
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "reduce",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_reduce, &auts[0])),
			rust: |auts| RustOut::Nfa(simulation::reduce(&auts[0])),
		},
		OpSpec {
			name: "fw_direct_simulation",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Num(cpp_fw_direct_simulation(&auts[0])),
			rust: |auts| RustOut::Num(hash_relation(&simulation::fw_direct_simulation(&auts[0]))),
		},
		OpSpec {
			name: "compute_relation",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Num(cpp_fw_direct_simulation(&auts[0])),
			rust: |auts| {
				RustOut::Num(hash_relation(&mata_core::ops::reduce::compute_relation(
					&auts[0],
				)))
			},
		},
		OpSpec {
			name: "fw_direct_simulation_bit_row",
			arity: 1,
			mutates: false,
			prepare: &["skip_no_bit_row_simulation"],
			cpp: |auts| CppOut::Num(cpp_fw_direct_simulation_bit_row(&auts[0])),
			rust: |auts| {
				RustOut::Num(fnv1a(
					simulation::bit_row_fw_direct_simulation(&auts[0]).rows(),
				))
			},
		},
		OpSpec {
			name: "identical_successor_classes",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive; the glue writes the array length.
				let classes =
					unsafe { mcb_identical_successor_classes(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(classes, len))
			},
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Words(simulation::identical_successor_classes(
					aut,
					aut.num_states(),
				))
			},
		},
	]
}
