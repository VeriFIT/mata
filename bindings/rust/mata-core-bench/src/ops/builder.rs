use mata_core::ops::builder::{create_random_nfa_tabakov_vardi, parse_explicit_from_mata};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_create_random_nfa_sparse(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_create_random_nfa_bitmap(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_parse_explicit_nfa(fixture: i32) -> *mut RawNfa;
}

macro_rules! parser_spec {
	($name:literal, $fixture:literal, $input:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				// SAFETY: the glue returns an owned NFA or null on a parse failure.
				let aut = unsafe { mcb_parse_explicit_nfa($fixture) };
				CppOut::Nfa(super::CppNfa::from_raw(aut))
			},
			rust: |_| RustOut::Nfa(parse_explicit_from_mata($input).expect("explicit NFA fixture")),
		}
	};
}

const PRINTED: &str = "@NFA-explicit\n%Alphabet-auto\n%Initial q2\n%Final q3\n\
	q2 <eps> q0\nq0 7 q3\nq3 4294967294 q3\n";
const SPARSE: &str = "@NFA\n%Initial q10 q2\n%Final q7\n\
	q10 11 q4\nq4 12 q7\nq2 11 q4\n";

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = vec![
		OpSpec {
			name: "create_random_nfa_sparse",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_create_random_nfa_sparse, &auts[0])),
			rust: |_| {
				RustOut::Nfa(
					create_random_nfa_tabakov_vardi(64, 2, 0.25, 0.375, 123)
						.expect("valid generator parameters"),
				)
			},
		},
		OpSpec {
			name: "create_random_nfa_bitmap",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_create_random_nfa_bitmap, &auts[0])),
			rust: |_| {
				RustOut::Nfa(
					create_random_nfa_tabakov_vardi(16, 2, 16.0, 0.25, 7)
						.expect("valid generator parameters"),
				)
			},
		},
	];
	specs.extend([
		parser_spec!("parse_explicit_nfa", 0, PRINTED),
		parser_spec!("parse_explicit_nfa_sparse", 1, SPARSE),
	]);
	specs
}
