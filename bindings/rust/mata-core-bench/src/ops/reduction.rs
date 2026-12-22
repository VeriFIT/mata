use std::ffi::{CString, c_char};
use std::sync::OnceLock;

use mata_core::Nfa;
use mata_core::ops::inclusion::{
	self, InclusionAlgorithm, are_equivalent_epsilon_as_symbol_with, are_equivalent_with,
	is_included_with,
};
use mata_core::ops::reduce::{
	self, ReductionAlgorithm, ReductionDirection, compute_partition_relation,
	quotient_by_simulation, symmetric_quotient_projection,
};
use mata_core::ops::residual;
use mata_core::ops::simulation::{PartitionRelation, fw_direct_simulation};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, RawNfa, bool1, bool2, nfa1};

unsafe extern "C" {
	fn mcb_reduce_simulation_backward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_with_forward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_with_backward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_after_forward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_after_backward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_with(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_residual_after(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_quotient_by_simulation_reachable(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_quotient_by_partition_reachable(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_compute_partition_relation(aut: *const RawNfa, hash: *mut u64) -> i32;
	fn mcb_is_included_hkc(smaller: *const RawNfa, bigger: *const RawNfa) -> i32;
	fn mcb_is_included_hkc_dispatch(smaller: *const RawNfa, bigger: *const RawNfa) -> i32;
	fn mcb_are_equivalent_hkc(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_are_equivalent_epsilon_as_symbol_antichains(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
	) -> i32;
	fn mcb_are_equivalent_epsilon_as_symbol_hkc(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_are_equivalent_hkc_self(aut: *const RawNfa) -> i32;
	fn mcb_reduce_sat_nfa(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_sat_dfa(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_sat_nfa_empty_epsilon(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_reduce_qbf(
		aut: *const RawNfa,
		solver: *const c_char,
		epsilon: *const c_char,
	) -> *mut RawNfa;
}

fn cpp_compute_partition_relation(aut: &CppNfa) -> u64 {
	let mut hash = 0;
	// SAFETY: both `aut` and the hash output slot are alive.
	let status = unsafe { mcb_compute_partition_relation(aut.as_ptr(), &raw mut hash) };
	assert_eq!(status, 0, "libmata threw");
	hash
}

/// FNV-1a over the size, the block of each element, then the length and the blocks of each row of the block
/// relation, as `cpp/ops/reduction.cc` hashes libmata's partition relation.
fn hash_partition_relation(relation: &PartitionRelation) -> u64 {
	fn step(hash: u64, value: usize) -> u64 {
		(hash ^ value as u64).wrapping_mul(0x0100_0000_01b3)
	}
	let block_of = relation.block_of();
	let mut hash = step(0xcbf2_9ce4_8422_2325, block_of.len());
	for &block in block_of {
		hash = step(hash, block);
	}
	for b in 0..relation.blocks() {
		let row = relation.row(b);
		hash = step(hash, row.len());
		for &column in row {
			hash = step(hash, column);
		}
	}
	hash
}

/// The quotient of the reachable states of `aut` by its forward direct simulation as a binary relation.
fn quotient_by_simulation_reachable(aut: &Nfa) -> Nfa {
	let relation = fw_direct_simulation(aut);
	let quot_proj = symmetric_quotient_projection(&relation);
	let states = aut.reachable_states();
	quotient_by_simulation(aut, &relation, &quot_proj, Some(&states)).0
}

/// The quotient of the reachable states of `aut` by its forward direct simulation as a partition relation.
fn quotient_by_partition_reachable(aut: &Nfa) -> Nfa {
	let relation = compute_partition_relation(aut);
	let quot_proj = relation.symmetric_quotient_projection();
	let states = aut.reachable_states();
	quotient_by_simulation(aut, &relation, &quot_proj, Some(&states)).0
}

fn reduce_spec(
	name: &'static str,
	cpp: fn(&mut [CppNfa]) -> CppOut,
	rust: fn(&mut [Nfa]) -> RustOut,
) -> OpSpec {
	OpSpec {
		name,
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp,
		rust,
	}
}

fn decision_spec(
	name: &'static str,
	arity: usize,
	cpp: fn(&mut [CppNfa]) -> CppOut,
	rust: fn(&mut [Nfa]) -> RustOut,
) -> OpSpec {
	OpSpec {
		name,
		arity,
		mutates: false,
		prepare: &[],
		cpp,
		rust,
	}
}

fn residual_specs() -> Vec<OpSpec> {
	use ReductionAlgorithm::{ResidualAfter, ResidualWith};
	use ReductionDirection::{Backward, Forward};
	vec![
		reduce_spec(
			"reduce_residual_with_forward",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_with_forward, &auts[0])),
			|auts| RustOut::Nfa(reduce::reduce(&auts[0], ResidualWith, Forward)),
		),
		reduce_spec(
			"reduce_residual_with_backward",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_with_backward, &auts[0])),
			|auts| RustOut::Nfa(reduce::reduce(&auts[0], ResidualWith, Backward)),
		),
		reduce_spec(
			"reduce_residual_after_forward",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_after_forward, &auts[0])),
			|auts| RustOut::Nfa(reduce::reduce(&auts[0], ResidualAfter, Forward)),
		),
		reduce_spec(
			"reduce_residual_after_backward",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_after_backward, &auts[0])),
			|auts| RustOut::Nfa(reduce::reduce(&auts[0], ResidualAfter, Backward)),
		),
		reduce_spec(
			"reduce_residual_with_raw",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_with, &auts[0])),
			|auts| RustOut::Nfa(residual::reduce_residual_with(&auts[0])),
		),
		reduce_spec(
			"reduce_residual_after_raw",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_residual_after, &auts[0])),
			|auts| RustOut::Nfa(residual::reduce_residual_after(&auts[0])),
		),
	]
}

fn simulation_specs() -> Vec<OpSpec> {
	vec![
		reduce_spec(
			"reduce_simulation_backward",
			|auts| CppOut::Nfa(nfa1(mcb_reduce_simulation_backward, &auts[0])),
			|auts| {
				RustOut::Nfa(reduce::reduce(
					&auts[0],
					ReductionAlgorithm::Simulation,
					ReductionDirection::Backward,
				))
			},
		),
		reduce_spec(
			"quotient_by_simulation_reachable",
			|auts| CppOut::Nfa(nfa1(mcb_quotient_by_simulation_reachable, &auts[0])),
			|auts| RustOut::Nfa(quotient_by_simulation_reachable(&auts[0])),
		),
		reduce_spec(
			"quotient_by_partition_reachable",
			|auts| CppOut::Nfa(nfa1(mcb_quotient_by_partition_reachable, &auts[0])),
			|auts| RustOut::Nfa(quotient_by_partition_reachable(&auts[0])),
		),
		reduce_spec(
			"compute_partition_relation",
			|auts| CppOut::Num(cpp_compute_partition_relation(&auts[0])),
			|auts| {
				RustOut::Num(hash_partition_relation(&compute_partition_relation(
					&auts[0],
				)))
			},
		),
	]
}

fn hkc_specs() -> Vec<OpSpec> {
	use InclusionAlgorithm::{Antichains, Hkc};
	vec![
		decision_spec(
			"is_included_hkc",
			2,
			|auts| CppOut::Bool(bool2(mcb_is_included_hkc, &auts[0], &auts[1])),
			|auts| RustOut::Bool(inclusion::is_included_hkc(&auts[0], &auts[1])),
		),
		decision_spec(
			"is_included_hkc_dispatch",
			2,
			|auts| CppOut::Bool(bool2(mcb_is_included_hkc_dispatch, &auts[0], &auts[1])),
			|auts| RustOut::Bool(is_included_with(&auts[0], &auts[1], Hkc)),
		),
		decision_spec(
			"are_equivalent_hkc",
			2,
			|auts| CppOut::Bool(bool2(mcb_are_equivalent_hkc, &auts[0], &auts[1])),
			|auts| RustOut::Bool(are_equivalent_with(&auts[0], &auts[1], Hkc)),
		),
		decision_spec(
			"are_equivalent_epsilon_as_symbol_with_antichains",
			2,
			|auts| {
				CppOut::Bool(bool2(
					mcb_are_equivalent_epsilon_as_symbol_antichains,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Bool(are_equivalent_epsilon_as_symbol_with(
					&auts[0], &auts[1], Antichains,
				))
			},
		),
		decision_spec(
			"are_equivalent_epsilon_as_symbol_with_hkc",
			2,
			|auts| {
				CppOut::Bool(bool2(
					mcb_are_equivalent_epsilon_as_symbol_hkc,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Bool(are_equivalent_epsilon_as_symbol_with(
					&auts[0], &auts[1], Hkc,
				))
			},
		),
		decision_spec(
			"are_equivalent_hkc_self",
			1,
			|auts| CppOut::Bool(bool1(mcb_are_equivalent_hkc_self, &auts[0])),
			|auts| RustOut::Bool(are_equivalent_with(&auts[0], &auts[0], Hkc)),
		),
	]
}

macro_rules! sat_spec {
	($name:literal, $cpp:ident, $kind:literal, $epsilon:literal) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1($cpp, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(
					reduce::reduce_sat(&auts[0], $kind, "cadical -q", $epsilon)
						.expect("a valid input and CaDiCaL available on PATH"),
				)
			},
		}
	};
}

/// Calls a `mcb` glue that takes the automaton plus two C strings.
fn nfa_qbf(
	op: unsafe extern "C" fn(*const RawNfa, *const c_char, *const c_char) -> *mut RawNfa,
	aut: &CppNfa,
) -> CppNfa {
	let solver = CString::new(fake_qbf_solver()).expect("no NUL in the solver command");
	let epsilon = CString::new("letter").expect("no NUL in epsilon");
	// SAFETY: `aut` and both strings are alive for the call; the result is owned and freed by `CppNfa`.
	CppNfa::from_raw(unsafe { op(aut.as_ptr(), solver.as_ptr(), epsilon.as_ptr()) })
}

/// No QBF solver is reachable here (neither `depqbf` nor `caqe` is packaged in nixpkgs), so the
/// differential check runs against a script that answers every formula UNSAT. Both sides then keep
/// the simulation upper bound, which still crosses the QDIMACS encoding and the solver protocol;
/// native QBF timing stays blocked until a real solver exists.
fn fake_qbf_solver() -> &'static str {
	static SOLVER: OnceLock<String> = OnceLock::new();
	SOLVER.get_or_init(|| {
		let path = std::env::temp_dir().join(format!("mcb-fake-qbf-solver-{}", std::process::id()));
		// Each process owns its script, so a concurrent worker cannot hold it open for another exec.
		std::process::Command::new("sh")
			.arg("-c")
			.arg("printf '#!/bin/sh\\necho \"s cnf 0\"\\nexit 20\\n' > \"$1\" && chmod 700 \"$1\"")
			.arg("sh")
			.arg(&path)
			.status()
			.expect("a writable fake QBF solver script");
		format!("\"{}\"", path.display())
	})
}

fn qbf_spec() -> OpSpec {
	OpSpec {
		name: "reduce_qbf_fake_solver",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| CppOut::Nfa(nfa_qbf(mcb_reduce_qbf, &auts[0])),
		rust: |auts| {
			RustOut::Nfa(
				reduce::reduce_qbf(&auts[0], fake_qbf_solver(), "letter")
					.expect("a valid input and the fake QBF solver writable"),
			)
		},
	}
}

fn sat_specs() -> Vec<OpSpec> {
	vec![
		sat_spec!("reduce_sat_nfa", mcb_reduce_sat_nfa, "nfa", "letter"),
		sat_spec!("reduce_sat_dfa", mcb_reduce_sat_dfa, "dfa", "letter"),
		sat_spec!(
			"reduce_sat_nfa_empty_epsilon",
			mcb_reduce_sat_nfa_empty_epsilon,
			"nfa",
			"empty"
		),
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	[
		residual_specs(),
		simulation_specs(),
		hkc_specs(),
		sat_specs(),
		vec![qbf_spec()],
	]
	.concat()
}

#[cfg(test)]
mod tests {
	use mata_core::Nfa;
	use mata_core::ops::residual;

	use crate::cpp::{CppNfa, nfa1};

	/// Equal-sized macrostates of this automaton are covered in a different order under libmata's insertion-ordered
	/// `SubsetMap` than under `std::unordered_map`, which reorders the final states of the result.
	#[test]
	fn residual_after_keeps_libmatas_order_of_final_states() {
		let mut aut = Nfa::with_states(8);
		for (source, symbol, target) in [
			(0, 1, 0),
			(1, 0, 2),
			(1, 0, 3),
			(1, 1, 3),
			(1, 1, 5),
			(2, 0, 2),
			(2, 0, 3),
			(2, 1, 0),
			(4, 0, 0),
			(4, 0, 2),
			(4, 0, 5),
			(4, 0, 6),
			(5, 0, 4),
			(5, 1, 2),
			(5, 1, 7),
			(6, 0, 0),
			(6, 0, 1),
			(6, 0, 6),
			(6, 1, 1),
			(6, 1, 3),
			(6, 1, 5),
			(7, 0, 1),
		] {
			aut.add_transition(source, symbol, target);
		}
		aut.initial = [7, 1].into_iter().collect();
		aut.final_ = [0, 1, 2].into_iter().collect();
		let cpp = CppNfa::from_flat(&mata_core::flat::encode(&aut)).expect("valid automaton");
		// The flat encoding keeps the order of the final states, which printing exposes.
		assert_eq!(
			mata_core::flat::encode(&residual::reduce_residual_after(&aut)),
			nfa1(super::mcb_reduce_residual_after, &cpp).to_flat()
		);
	}
}
