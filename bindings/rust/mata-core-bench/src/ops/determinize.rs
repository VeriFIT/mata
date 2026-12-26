use mata_core::Nfa;
use mata_core::ops::determinize::{self, DeterminizationAlgorithm, DeterminizationReduction};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa1, words1};

unsafe extern "C" {
	fn mcb_determinize_classical(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_classical_bisim(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_classical_sim(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_classical_adaptive(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_bisim(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_sim(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_adaptive(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_classical_subset_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_classical_callback(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_restricted_classical(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_restricted_four_russians(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_observed_classical(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_observed_four_russians(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_classical_bisim_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_classical_sim_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_classical_adaptive_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_bisim_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_sim_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_determinize_adaptive_map(aut: *const RawNfa, len: *mut usize) -> *mut u32;
}

fn restricted_symbols(aut: &Nfa) -> Vec<mata_core::Symbol> {
	aut.get_symbols_to_work_with()
		.into_iter()
		.step_by(2)
		.collect()
}

fn flatten_subsets(subsets: &[Vec<mata_core::State>]) -> Vec<u32> {
	let mut words =
		Vec::with_capacity(1 + subsets.iter().map(|subset| subset.len() + 1).sum::<usize>());
	words.push(subsets.len() as u32);
	for subset in subsets {
		words.push(subset.len() as u32);
		words.extend_from_slice(subset);
	}
	words
}

/// `mata::nfa::determinize(aut, ..., {{"algorithm", ...}, {"reduction", ...}})` on both sides; the reduction
/// trims the input itself.
macro_rules! reduction_spec {
	($name:literal, $glue:ident, $algorithm:ident, $reduction:ident) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1($glue, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(determinize::determinize(
					&auts[0],
					DeterminizationAlgorithm::$algorithm,
					DeterminizationReduction::$reduction,
				))
			},
		}
	};
}

fn gap_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "determinize_classical",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize_classical, &auts[0])),
			rust: |auts| RustOut::Nfa(determinize::determinize_classical(&auts[0])),
		},
		OpSpec {
			name: "determinize_classical_subset_map",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Words(words1(mcb_determinize_classical_subset_map, &auts[0])),
			rust: |auts| {
				let (_, subsets) = determinize::determinize_classical_with_subset_map(&auts[0]);
				RustOut::Words(flatten_subsets(&subsets))
			},
		},
		OpSpec {
			name: "determinize_classical_callback",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize_classical_callback, &auts[0])),
			rust: |auts| {
				let mut discoveries = 0;
				RustOut::Nfa(determinize::determinize_classical_with_callback(
					&auts[0],
					|_, _, _| {
						discoveries += 1;
						discoveries < 8
					},
				))
			},
		},
		OpSpec {
			name: "determinize_restricted_classical",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize_restricted_classical, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(determinize::determinize_restricted(
					&auts[0],
					&restricted_symbols(&auts[0]),
					DeterminizationAlgorithm::Classical,
					DeterminizationReduction::None,
				))
			},
		},
		OpSpec {
			name: "determinize_restricted_four_russians",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize_restricted_four_russians, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(determinize::determinize_restricted(
					&auts[0],
					&restricted_symbols(&auts[0]),
					DeterminizationAlgorithm::FourRussians,
					DeterminizationReduction::None,
				))
			},
		},
	]
}

macro_rules! observed_spec {
	($name:literal, $glue:ident, $algorithm:ident) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1($glue, &auts[0])),
			rust: |auts| observed(&auts[0], DeterminizationAlgorithm::$algorithm),
		}
	};
}

fn observed(aut: &Nfa, algorithm: DeterminizationAlgorithm) -> RustOut {
	let symbols = restricted_symbols(aut);
	let (_, subsets) = determinize::determinize_with_subset_map_and_callback(
		aut,
		algorithm,
		Some(&symbols),
		|_, state, _| state < 1023,
	);
	RustOut::Words(flatten_subsets(&subsets))
}

macro_rules! reduction_map_spec {
	($name:literal, $glue:ident, $algorithm:ident, $reduction:ident) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1($glue, &auts[0])),
			rust: |auts| {
				let (_, subsets) = determinize::determinize_with_subset_map(
					&auts[0],
					DeterminizationAlgorithm::$algorithm,
					DeterminizationReduction::$reduction,
					None,
				);
				RustOut::Words(flatten_subsets(&subsets))
			},
		}
	};
}

fn reduction_map_specs() -> [OpSpec; 6] {
	[
		reduction_map_spec!(
			"determinize_classical_bisim_map",
			mcb_determinize_classical_bisim_map,
			Classical,
			Bisimulation
		),
		reduction_map_spec!(
			"determinize_classical_sim_map",
			mcb_determinize_classical_sim_map,
			Classical,
			Simulation
		),
		reduction_map_spec!(
			"determinize_classical_adaptive_map",
			mcb_determinize_classical_adaptive_map,
			Classical,
			Adaptive
		),
		reduction_map_spec!(
			"determinize_bisim_map",
			mcb_determinize_bisim_map,
			FourRussians,
			Bisimulation
		),
		reduction_map_spec!(
			"determinize_sim_map",
			mcb_determinize_sim_map,
			FourRussians,
			Simulation
		),
		reduction_map_spec!(
			"determinize_adaptive_map",
			mcb_determinize_adaptive_map,
			FourRussians,
			Adaptive
		),
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = gap_specs();
	specs.extend([
		observed_spec!(
			"determinize_observed_classical",
			mcb_determinize_observed_classical,
			Classical
		),
		observed_spec!(
			"determinize_observed_four_russians",
			mcb_determinize_observed_four_russians,
			FourRussians
		),
	]);
	specs.extend([
		reduction_spec!(
			"determinize_bisim",
			mcb_determinize_bisim,
			FourRussians,
			Bisimulation
		),
		reduction_spec!(
			"determinize_sim",
			mcb_determinize_sim,
			FourRussians,
			Simulation
		),
		reduction_spec!(
			"determinize_adaptive",
			mcb_determinize_adaptive,
			FourRussians,
			Adaptive
		),
		reduction_spec!(
			"determinize_classical_bisim",
			mcb_determinize_classical_bisim,
			Classical,
			Bisimulation
		),
		reduction_spec!(
			"determinize_classical_sim",
			mcb_determinize_classical_sim,
			Classical,
			Simulation
		),
		reduction_spec!(
			"determinize_classical_adaptive",
			mcb_determinize_classical_adaptive,
			Classical,
			Adaptive
		),
	]);
	specs.extend(reduction_map_specs());
	specs
}
