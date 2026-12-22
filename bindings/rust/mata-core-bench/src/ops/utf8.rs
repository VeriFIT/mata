use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_decode_utf8(aut: *const RawNfa) -> *mut RawNfa;
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![OpSpec {
		name: "decode_utf8",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| CppOut::Nfa(nfa1(mcb_decode_utf8, &auts[0])),
		rust: |auts| RustOut::Nfa(auts[0].decode_utf8()),
	}]
}
