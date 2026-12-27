use mata_core::Nfa;
use mata_core::ops::regex::{RegexError, RegexPrintMode};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppText, RawNfa, RawText};

unsafe extern "C" {
	fn mcb_print_to_regex(aut: *const RawNfa, readable: i32, failed: *mut i32) -> *mut RawText;
	fn mcb_print_to_smtlib_regex(
		aut: *const RawNfa,
		readable: i32,
		failed: *mut i32,
	) -> *mut RawText;
}

type Print = unsafe extern "C" fn(*const RawNfa, i32, *mut i32) -> *mut RawText;

fn cpp_print(op: Print, aut: &CppNfa, mode: RegexPrintMode) -> CppOut {
	let mut failed = 0;
	// SAFETY: `aut` is alive; the glue sets `failed`.
	let text = unsafe {
		op(
			aut.as_ptr(),
			i32::from(mode == RegexPrintMode::Readable),
			&raw mut failed,
		)
	};
	let text = CppText::from_raw(text).expect("the glue returns a string");
	CppOut::Text(if failed == 0 { Ok(text) } else { Err(text) })
}

/// The result, or the exception libmata throws instead, as `cpp/ops/regex.cc` writes it.
fn rust_print(printed: Result<String, RegexError>) -> RustOut {
	RustOut::Text(printed.map_err(|error| {
		let kind = if error.is_invalid_argument() {
			"invalid_argument"
		} else {
			"length_error"
		};
		format!("{kind}: {error}")
	}))
}

macro_rules! print_spec {
	($name:literal, $cpp_op:ident, $rust_op:ident, $mode:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_print($cpp_op, &auts[0], $mode),
			rust: |auts| rust_print(Nfa::$rust_op(&auts[0], $mode)),
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		print_spec!(
			"print_to_regex_fast",
			mcb_print_to_regex,
			print_to_regex,
			RegexPrintMode::Fast
		),
		print_spec!(
			"print_to_regex_readable",
			mcb_print_to_regex,
			print_to_regex,
			RegexPrintMode::Readable
		),
		print_spec!(
			"print_to_smtlib_regex_fast",
			mcb_print_to_smtlib_regex,
			print_to_smtlib_regex,
			RegexPrintMode::Fast
		),
		print_spec!(
			"print_to_smtlib_regex_readable",
			mcb_print_to_smtlib_regex,
			print_to_smtlib_regex,
			RegexPrintMode::Readable
		),
	]
}
