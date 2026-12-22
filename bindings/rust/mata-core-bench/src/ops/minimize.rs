use mata_core::ops::minimize;

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_minimize_hopcroft(aut: *const RawNfa) -> *mut RawNfa;
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![OpSpec {
		name: "minimize_hopcroft",
		arity: 1,
		mutates: false,
		// libmata's input contract: a trimmed DFA.
		prepare: &["determinize", "trim", "skip_empty_language"],
		cpp: |auts| CppOut::Nfa(nfa1(mcb_minimize_hopcroft, &auts[0])),
		rust: |auts| {
			RustOut::Nfa(minimize::minimize_hopcroft(&auts[0]).expect("a deterministic input"))
		},
	}]
}
