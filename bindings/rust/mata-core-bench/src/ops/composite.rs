use mata_core::ops::{composite, determinize, inclusion, lang_difference};
use mata_sys::ffi;

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_complement_classical(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_minimize_auto(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_minimize_brzozowski(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_complement_dispatch(aut: *const RawNfa, algorithm: i32) -> *mut RawNfa;
	fn mcb_minimize_hopcroft_nondet(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_minimize_dispatch(aut: *const RawNfa, algorithm: i32) -> *mut RawNfa;
}

type NfaCode1 = unsafe extern "C" fn(*const RawNfa, i32) -> *mut RawNfa;

fn nfa_code1(op: NfaCode1, aut: &super::CppNfa, code: i32) -> super::CppNfa {
	// SAFETY: `aut` is alive; the result is owned by the caller.
	super::CppNfa::from_raw(unsafe { op(aut.as_ptr(), code) })
}

macro_rules! complement_dispatch_spec {
	($name:literal, $code:literal, $algorithm:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa_code1(mcb_complement_dispatch, &auts[0], $code)),
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Nfa(composite::complement(
					aut,
					&inclusion::used_symbols(&aut.delta),
					$algorithm,
				))
			},
		}
	};
}

macro_rules! minimize_dispatch_spec {
	($name:literal, $code:literal, $algorithm:expr, $prepare:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: $prepare,
			cpp: |auts| CppOut::Nfa(nfa_code1(mcb_minimize_dispatch, &auts[0], $code)),
			rust: |auts| {
				RustOut::Nfa(
					composite::minimize(&auts[0], $algorithm).expect("deterministic input"),
				)
			},
		}
	};
}

const BUDGET: usize = 16;
const LIMITS: ffi::Limits = ffi::Limits { max_states: BUDGET };
const SYMBOLS: [u32; 2] = [0, 1];

fn legacy_ref(aut: &CppNfa) -> &ffi::Nfa {
	// SAFETY: both opaque types denote `mata::nfa::Nfa`, and `aut` keeps it alive.
	unsafe { &*aut.as_ptr().cast::<ffi::Nfa>() }
}

fn bounded_cpp(raw: *mut ffi::Nfa) -> CppOut {
	CppOut::OptionalNfa((!raw.is_null()).then(|| CppNfa::from_raw(raw.cast())))
}

macro_rules! bounded_complement_spec {
	($name:literal, $algorithm:ident) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				bounded_cpp(
					ffi::complement_within(
						legacy_ref(&auts[0]),
						&SYMBOLS,
						ffi::Complementation::$algorithm,
						&LIMITS,
					)
					.expect("valid complement")
					.into_raw(),
				)
			},
			rust: |auts| {
				RustOut::OptionalNfa(composite::complement_within(
					&auts[0],
					&SYMBOLS,
					composite::ComplementAlgorithm::$algorithm,
					BUDGET,
				))
			},
		}
	};
}

macro_rules! bounded_minimize_spec {
	($name:literal, $algorithm:ident, $prepare:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: $prepare,
			cpp: |auts| {
				bounded_cpp(
					ffi::minimize_within(
						legacy_ref(&auts[0]),
						ffi::Minimization::$algorithm,
						&LIMITS,
					)
					.expect("valid minimization")
					.into_raw(),
				)
			},
			rust: |auts| {
				RustOut::OptionalNfa(
					composite::minimize_within(
						&auts[0],
						composite::MinimizeAlgorithm::$algorithm,
						BUDGET,
					)
					.expect("valid minimization"),
				)
			},
		}
	};
}

fn bounded_specs() -> [OpSpec; 7] {
	[
		OpSpec {
			name: "determinize_within",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				bounded_cpp(
					ffi::determinize_within(legacy_ref(&auts[0]), &LIMITS)
						.expect("valid determinization")
						.into_raw(),
				)
			},
			rust: |auts| RustOut::OptionalNfa(determinize::determinize_within(&auts[0], BUDGET)),
		},
		OpSpec {
			name: "difference_within",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				bounded_cpp(
					ffi::difference_within(legacy_ref(&auts[0]), legacy_ref(&auts[1]), &LIMITS)
						.expect("valid difference")
						.into_raw(),
				)
			},
			rust: |auts| {
				RustOut::OptionalNfa(lang_difference::difference_within(
					&auts[0], &auts[1], BUDGET,
				))
			},
		},
		bounded_complement_spec!("complement_within_classical", Classical),
		bounded_complement_spec!("complement_within_brzozowski", Brzozowski),
		bounded_minimize_spec!(
			"minimize_within_hopcroft",
			Hopcroft,
			&["remove_epsilon", "determinize", "trim"]
		),
		bounded_minimize_spec!("minimize_within_hopcroft_nondet", HopcroftNondet, &[]),
		bounded_minimize_spec!("minimize_within_brzozowski", Brzozowski, &[]),
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = vec![
		OpSpec {
			name: "complement_classical",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_complement_classical, &auts[0])),
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Nfa(composite::complement_classical(
					aut,
					&inclusion::used_symbols(&aut.delta),
				))
			},
		},
		OpSpec {
			name: "minimize_auto",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_minimize_auto, &auts[0])),
			rust: |auts| RustOut::Nfa(composite::minimize_auto(&auts[0])),
		},
		OpSpec {
			name: "minimize_brzozowski",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_minimize_brzozowski, &auts[0])),
			rust: |auts| RustOut::Nfa(composite::minimize_brzozowski(&auts[0])),
		},
		complement_dispatch_spec!(
			"complement_dispatch_classical",
			0,
			composite::ComplementAlgorithm::Classical
		),
		complement_dispatch_spec!(
			"complement_dispatch_brzozowski",
			1,
			composite::ComplementAlgorithm::Brzozowski
		),
		OpSpec {
			name: "minimize_hopcroft_nondet",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_minimize_hopcroft_nondet, &auts[0])),
			rust: |auts| RustOut::Nfa(composite::minimize_hopcroft_nondet(&auts[0])),
		},
		minimize_dispatch_spec!(
			"minimize_dispatch_auto",
			0,
			composite::MinimizeAlgorithm::Auto,
			&[]
		),
		minimize_dispatch_spec!(
			"minimize_dispatch_hopcroft_nondet",
			1,
			composite::MinimizeAlgorithm::HopcroftNondet,
			&[]
		),
		minimize_dispatch_spec!(
			"minimize_dispatch_hopcroft",
			2,
			composite::MinimizeAlgorithm::Hopcroft,
			&["determinize", "trim", "skip_empty_language"]
		),
		minimize_dispatch_spec!(
			"minimize_dispatch_brzozowski",
			3,
			composite::MinimizeAlgorithm::Brzozowski,
			&[]
		),
	];
	specs.extend(bounded_specs());
	specs
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{canon_cpp, canon_rust};
	use mata_core::{EPSILON, Nfa, flat};

	#[test]
	fn bounded_specs_match_on_acceptance_and_rejection_of_the_construction() {
		let short = Nfa::from_word(&[1, EPSILON, 1]);
		let trimmed_dfa = Nfa::from_word(&[1, 1]);
		let long = Nfa::from_word(&[1; BUDGET]);
		for spec in bounded_specs() {
			let short = if spec.prepare.is_empty() {
				&short
			} else {
				&trimmed_dfa
			};
			for (lhs, fits) in [(short, true), (&long, false)] {
				let mut rust_inputs = vec![lhs.clone()];
				rust_inputs.resize_with(spec.arity, || Nfa::from_word(&[0]));
				let mut cpp_inputs: Vec<_> = rust_inputs
					.iter()
					.map(|aut| CppNfa::from_flat(&flat::encode(aut)).unwrap())
					.collect();
				let reference = (spec.cpp)(&mut cpp_inputs);
				assert!(
					matches!(&reference, CppOut::OptionalNfa(out) if out.is_some() == fits),
					"{}: expected fits = {fits}",
					spec.name
				);
				let actual = (spec.rust)(&mut rust_inputs);
				assert_eq!(
					canon_cpp::<Nfa>(reference, &cpp_inputs, &rust_inputs),
					canon_rust(actual, &rust_inputs),
					"{}: expected fits = {fits}",
					spec.name
				);
			}
		}
	}
}
