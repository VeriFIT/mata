use std::fmt::Write as _;

use mata_core::nfaintv::Interval;
use mata_core::nftintv::NftIntv;
use mata_core::ops::nftintv::{
	builder, composition, inclusion, product, projection, reduce, structural,
};
use mata_core::{DONT_CARE, EPSILON, JumpMode, Levels, Nft};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, CppText, RawNft, RawText};

unsafe extern "C" {
	fn mcb_nftintv_print(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_dot(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_project_out(aut: *const RawNft, level: u32) -> *mut RawText;
	fn mcb_nftintv_project_out_append(aut: *const RawNft, level: u32) -> *mut RawText;
	fn mcb_nftintv_project_to(aut: *const RawNft, level: u32) -> *mut RawText;
	fn mcb_nftintv_reduce(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_determinize(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_minimize(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_revert(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_trim(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_remove_epsilon(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_unwind(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_invert_levels(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_invert_levels_append(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_insert_level(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_complete(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_complement(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_words(aut: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_apply_word(aut: *const RawNft, failed: *mut i32) -> *mut RawText;
	fn mcb_nftintv_union(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_concatenate(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_concatenate_keep_epsilon(lhs: *const RawNft, rhs: *const RawNft)
	-> *mut RawText;
	fn mcb_nftintv_concatenate_custom_epsilon(
		lhs: *const RawNft,
		rhs: *const RawNft,
	) -> *mut RawText;
	fn mcb_nftintv_intersection(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_intersection_append(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_intersection_no_jump(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_compose(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawText;
	fn mcb_nftintv_identity(chain: bool) -> *mut RawText;
	fn mcb_nftintv_included(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nftintv_last_error() -> *mut RawText;
	fn mcb_nftintv_equivalent(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nftintv_member(aut: *const RawNft, which: u32, failed: *mut i32) -> i32;
}

fn text(raw: *mut RawText) -> CppOut {
	CppOut::Text(Ok(
		CppText::from_raw(raw).expect("libmata interval NFT operation")
	))
}

unsafe extern "C" fn project_out_1(aut: *const RawNft) -> *mut RawText {
	// SAFETY: `aut` is alive for the call and its result is owned by the glue.
	unsafe { mcb_nftintv_project_out(aut, 1) }
}

unsafe extern "C" fn project_out_1_append(aut: *const RawNft) -> *mut RawText {
	// SAFETY: `aut` is alive for the call and its result is owned by the glue.
	unsafe { mcb_nftintv_project_out_append(aut, 1) }
}

unsafe extern "C" fn project_to_0(aut: *const RawNft) -> *mut RawText {
	// SAFETY: `aut` is alive for the call and its result is owned by the glue.
	unsafe { mcb_nftintv_project_to(aut, 0) }
}

fn cpp1(aut: &mut [CppNft], op: unsafe extern "C" fn(*const RawNft) -> *mut RawText) -> CppOut {
	// SAFETY: the automaton is alive and `op` does not retain its pointer.
	text(unsafe { op(aut[0].as_ptr()) })
}

fn cpp2(
	aut: &mut [CppNft],
	op: unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawText,
) -> CppOut {
	// SAFETY: both automata are alive and `op` does not retain their pointers.
	text(unsafe { op(aut[0].as_ptr(), aut[1].as_ptr()) })
}

fn rust_text(aut: &NftIntv) -> RustOut {
	RustOut::Text(Ok(builder::print_to_mata(aut)))
}

macro_rules! unary_specs {
	($($name:literal, $cpp:ident, $rust:expr;)+) => {
		[$(
			NftSpec {
				name: $name,
				arity: 1,
				mutates: false,
				prepare: &[],
				cpp: |aut| cpp1(aut, $cpp),
				rust: |aut| rust_text(&($rust)(NftIntv::from_nft(&aut[0]))),
			},
		)+]
	};
}

fn unary() -> [NftSpec; 14] {
	// apply-word and project-out-1 are hand-written below: the first needs the glue's failed
	// flag, the second skips one-level inputs before the Rust side can assert.
	unary_specs! {
		"nftintv-print", mcb_nftintv_print, |a: NftIntv| a;
		"nftintv-reduce", mcb_nftintv_reduce, |a: NftIntv| reduce::reduce(&a);
		"nftintv-determinize", mcb_nftintv_determinize, |a: NftIntv| reduce::determinize(&a);
		"nftintv-minimize", mcb_nftintv_minimize, |a: NftIntv| reduce::minimize_brzozowski(&a);
		"nftintv-revert", mcb_nftintv_revert, |a: NftIntv| structural::revert(&a);
		"nftintv-trim", mcb_nftintv_trim, |mut a: NftIntv| { a.trim(); a };
		"nftintv-remove-epsilon", mcb_nftintv_remove_epsilon, |a: NftIntv| structural::remove_epsilon(&a, EPSILON);
		"nftintv-unwind", mcb_nftintv_unwind, |a: NftIntv| a.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol).expect("valid levels");
		"nftintv-invert-levels", mcb_nftintv_invert_levels, |a: NftIntv| projection::invert_levels(&a, JumpMode::RepeatSymbol).expect("valid levels");
		"nftintv-invert-levels-append", mcb_nftintv_invert_levels_append, |a: NftIntv| projection::invert_levels(&a, JumpMode::AppendDontCares).expect("valid levels");
		"nftintv-insert-level", mcb_nftintv_insert_level, |a: NftIntv| projection::insert_level(&a, 1, &[], JumpMode::RepeatSymbol);
		"nftintv-complete", mcb_nftintv_complete, |mut a: NftIntv| { a.make_complete(&[Interval::new(0, 4)], None); a };
		"nftintv-complement", mcb_nftintv_complement, |a: NftIntv| inclusion::complement(&a, &[Interval::new(0, 4)]).expect("valid levels");
		"nftintv-project-to-0", project_to_0, |a: NftIntv| projection::project_to(&a, &[0], JumpMode::RepeatSymbol).expect("a level remains");
	}
}

fn words(aut: &mut [CppNft]) -> CppOut {
	// SAFETY: the automaton is alive and the returned text is owned by the glue.
	text(unsafe { mcb_nftintv_words(aut[0].as_ptr()) })
}

fn words_rust(aut: &mut [Nft]) -> RustOut {
	let aut = NftIntv::from_nft(&aut[0]);
	let mut result = String::new();
	for word in aut
		.get_words(Some(3), JumpMode::RepeatSymbol)
		.expect("repeat jumps")
	{
		for interval in word {
			write!(result, "{}:{} ", interval.lo, interval.hi)
				.expect("writing to a string cannot fail");
		}
		result.push('\n');
	}
	RustOut::Text(Ok(result))
}

fn member(aut: &mut [CppNft], which: u32) -> CppOut {
	let mut failed = 0;
	// SAFETY: the automaton and status pointer are live; nothing is retained.
	let result = unsafe { mcb_nftintv_member(aut[0].as_ptr(), which, &raw mut failed) };
	if failed == 0 {
		assert!(result >= 0, "libmata threw");
		return CppOut::Bool(result != 0);
	}
	// libmata threw; report the glue's message as `Text`, like the Rust side does.
	let CppOut::Text(Ok(message)) =
		// SAFETY: no arguments; the glue returns an owned string.
		text(unsafe { mcb_nftintv_last_error() })
	else {
		unreachable!("the glue returns text");
	};
	CppOut::Text(Err(message))
}

fn member_rust(aut: &mut [Nft], which: u32) -> RustOut {
	let words = if which == 0 {
		vec![vec![1], vec![1]]
	} else {
		vec![vec![1], vec![2]]
	};
	match NftIntv::from_nft(&aut[0]).is_in_lang_by_levels(
		&words,
		false,
		JumpMode::RepeatSymbol,
		true,
	) {
		Ok(result) => RustOut::Bool(result),
		// Both sides report the rejected track count in libmata's wording.
		Err(error) => RustOut::Text(Err(error.to_string())),
	}
}

fn member_correlated_cpp(aut: &mut [CppNft]) -> CppOut {
	member(aut, 0)
}

fn member_uncorrelated_cpp(aut: &mut [CppNft]) -> CppOut {
	member(aut, 1)
}

fn member_correlated_rust(aut: &mut [Nft]) -> RustOut {
	member_rust(aut, 0)
}

fn member_uncorrelated_rust(aut: &mut [Nft]) -> RustOut {
	member_rust(aut, 1)
}

fn apply_word_cpp(aut: &mut [CppNft]) -> CppOut {
	let mut failed = 0;
	// SAFETY: the automaton and status pointer are live and the result is owned by the glue.
	let result = unsafe { mcb_nftintv_apply_word(aut[0].as_ptr(), &raw mut failed) };
	if failed == 0 {
		text(result)
	} else {
		// libmata threw; the glue returns the message text itself, like the Rust side's `Err`.
		let CppOut::Text(Ok(message)) = text(result) else {
			unreachable!("the glue returns text");
		};
		CppOut::Text(Err(message))
	}
}

macro_rules! binary_specs {
	($($name:literal, $cpp:ident, $rust:expr;)+) => {
		[$(
			NftSpec {
				name: $name,
				arity: 2,
				mutates: false,
				prepare: &["require_equal_levels", "skip_unwindable"],
				cpp: |aut| cpp2(aut, $cpp),
				rust: |aut| rust_text(&($rust)(NftIntv::from_nft(&aut[0]), NftIntv::from_nft(&aut[1]))),
			},
		)+]
	};
}

fn binary() -> [NftSpec; 8] {
	binary_specs! {
		"nftintv-union", mcb_nftintv_union, |a: NftIntv, b: NftIntv| structural::union_nondet(&a, &b);
		"nftintv-concatenate", mcb_nftintv_concatenate, |a: NftIntv, b: NftIntv| structural::concatenate(&a, &b);
		"nftintv-concatenate-keep-epsilon", mcb_nftintv_concatenate_keep_epsilon, |a: NftIntv, b: NftIntv| structural::concatenate_eps(&a, &b, EPSILON, true);
		"nftintv-concatenate-custom-epsilon", mcb_nftintv_concatenate_custom_epsilon, |a: NftIntv, b: NftIntv| structural::concatenate_eps(&a, &b, 7, false);
		"nftintv-intersection", mcb_nftintv_intersection, |a: NftIntv, b: NftIntv| product::intersection(&a, &b, None, JumpMode::RepeatSymbol, u32::MAX, u32::MAX).expect("equal levels");
		"nftintv-intersection-append", mcb_nftintv_intersection_append, |a: NftIntv, b: NftIntv| product::intersection(&a, &b, None, JumpMode::AppendDontCares, u32::MAX, u32::MAX).expect("equal levels");
		"nftintv-intersection-no-jump", mcb_nftintv_intersection_no_jump, |a: NftIntv, b: NftIntv| product::intersection(&a, &b, None, JumpMode::NoJump, u32::MAX, u32::MAX).expect("equal levels");
		"nftintv-compose", mcb_nftintv_compose, |a: NftIntv, b: NftIntv| composition::compose(&a, &b, &[1], &[0], true, JumpMode::RepeatSymbol, composition::CompositionMode::Auto, composition::CompositionNormalization::Auto).expect("composition");
	}
}

fn identity(chain: bool) -> RustOut {
	let wide = Interval::new(1, 1_000_000);
	let mut jump = NftIntv::with_levels(Levels {
		num_levels: 2,
		levels: vec![0],
	});
	jump.initial.insert(0);
	jump.final_.insert(0);
	jump.add_transition(0, wide, 0);
	let mut input = if chain {
		NftIntv::with_levels(Levels {
			num_levels: 2,
			levels: vec![0, 1, 0],
		})
	} else {
		NftIntv::with_levels(Levels {
			num_levels: 1,
			levels: vec![0, 0],
		})
	};
	input.initial.insert(0);
	input.add_transition(0, wide, 1);
	if chain {
		input.final_.insert(2);
		input.add_transition(1, wide, 2);
	} else {
		input.final_.insert(1);
	}
	let result = composition::compose_identity_jumps(
		&input,
		&jump,
		u32::from(chain),
		0,
		false,
		composition::CompositionNormalization::Trim,
	)
	.expect("valid identity composition")
	.expect("identity domain applies");
	rust_text(&result)
}

fn project_out_1_append_spec() -> NftSpec {
	NftSpec {
		name: "nftintv-project-out-1-append",
		arity: 1,
		mutates: false,
		prepare: &["skip_single_level"],
		cpp: |aut| cpp1(aut, project_out_1_append),
		rust: |aut| {
			rust_text(
				&projection::project_out(
					&NftIntv::from_nft(&aut[0]),
					&[1],
					JumpMode::AppendDontCares,
				)
				.expect("a level remains"),
			)
		},
	}
}

fn dot_spec() -> NftSpec {
	NftSpec {
		name: "nftintv-dot",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| cpp1(aut, mcb_nftintv_dot),
		rust: |aut| {
			RustOut::Text(Ok(builder::print_to_dot(
				&NftIntv::from_nft(&aut[0]),
				true,
				true,
				-1,
			)))
		},
	}
}

pub(super) fn specs() -> Vec<NftSpec> {
	let mut specs = unary().into_iter().collect::<Vec<_>>();
	specs.push(NftSpec {
		name: "nftintv-words",
		arity: 1,
		mutates: false,
		prepare: &["skip_unwindable"],
		cpp: words,
		rust: words_rust,
	});
	specs.push(dot_spec());
	specs.extend([
		NftSpec {
			name: "nftintv-member-correlated",
			arity: 1,
			mutates: false,
			prepare: &["skip_unwindable"],
			cpp: member_correlated_cpp,
			rust: member_correlated_rust,
		},
		NftSpec {
			name: "nftintv-member-uncorrelated",
			arity: 1,
			mutates: false,
			prepare: &["skip_unwindable"],
			cpp: member_uncorrelated_cpp,
			rust: member_uncorrelated_rust,
		},
	]);
	specs.extend([
		NftSpec {
			name: "nftintv-identity-parallel",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				// SAFETY: the glue returns an owning string and retains no pointers.
				text(unsafe { mcb_nftintv_identity(false) })
			},
			rust: |_| identity(false),
		},
		NftSpec {
			name: "nftintv-identity-chain",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				// SAFETY: the glue returns an owning string and retains no pointers.
				text(unsafe { mcb_nftintv_identity(true) })
			},
			rust: |_| identity(true),
		},
	]);
	specs.extend(inclusion_specs());

	specs.push(NftSpec {
		name: "nftintv-apply-word",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: apply_word_cpp,
		rust: |aut| {
			RustOut::Text(
				match projection::apply_word(
					&NftIntv::from_nft(&aut[0]),
					&[1],
					0,
					true,
					JumpMode::RepeatSymbol,
				) {
					Ok(result) => Ok(builder::print_to_mata(&result)),
					Err(error) => Err(error.to_string()),
				},
			)
		},
	});
	specs.push(NftSpec {
		name: "nftintv-project-out-1",
		arity: 1,
		mutates: false,
		// A single-level input has no level 1 to project out; the C++ glue rejects it with an
		// exception, so skip before the Rust side asserts.
		prepare: &["skip_single_level"],
		cpp: |aut| cpp1(aut, project_out_1),
		rust: |aut| {
			rust_text(
				&projection::project_out(&NftIntv::from_nft(&aut[0]), &[1], JumpMode::RepeatSymbol)
					.expect("a level remains"),
			)
		},
	});
	specs.push(project_out_1_append_spec());
	specs.extend(binary());
	specs
}

fn inclusion_specs() -> [NftSpec; 2] {
	let included = |aut: &mut [CppNft]| {
		// SAFETY: both automata are alive and no pointer is retained.
		let result = unsafe { mcb_nftintv_included(aut[0].as_ptr(), aut[1].as_ptr()) };
		assert!(result >= 0, "libmata threw");
		CppOut::Bool(result != 0)
	};
	let equivalent = |aut: &mut [CppNft]| {
		// SAFETY: both automata are alive and no pointer is retained.
		let result = unsafe { mcb_nftintv_equivalent(aut[0].as_ptr(), aut[1].as_ptr()) };
		assert!(result >= 0, "libmata threw");
		CppOut::Bool(result != 0)
	};
	[
		NftSpec {
			name: "nftintv-included",
			arity: 2,
			mutates: false,
			prepare: &["skip_unwindable"],
			cpp: included,
			rust: |aut| {
				RustOut::Bool(
					inclusion::is_included(
						&NftIntv::from_nft(&aut[0]),
						&NftIntv::from_nft(&aut[1]),
						JumpMode::RepeatSymbol,
					)
					.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nftintv-equivalent",
			arity: 2,
			mutates: false,
			prepare: &["skip_unwindable"],
			cpp: equivalent,
			rust: |aut| {
				RustOut::Bool(
					inclusion::are_equivalent(
						&NftIntv::from_nft(&aut[0]),
						&NftIntv::from_nft(&aut[1]),
						JumpMode::RepeatSymbol,
					)
					.expect("valid levels"),
				)
			},
		},
	]
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::check_nft_fixture;

	fn spec(name: &str) -> NftSpec {
		specs()
			.into_iter()
			.find(|spec| spec.name == name)
			.expect(name)
	}

	fn jump_fixture() -> Nft {
		let mut aut = Nft::with_states(3, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.levels.set(1, 1);
		for symbol in 1..=3 {
			aut.aut.add_transition(0, symbol, 0);
		}
		aut.aut.add_transition(0, DONT_CARE, 1);
		aut.aut.add_transition(1, EPSILON, 2);
		aut.aut.add_transition(2, 4, 0);
		aut
	}

	fn merge_fixture() -> Nft {
		let mut aut = Nft::with_states(2, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.levels.set(1, 1);
		for symbol in 1..=8 {
			aut.aut.add_transition(0, symbol, 1);
			aut.aut.add_transition(1, symbol, 0);
		}
		aut
	}

	fn path_fixture() -> Nft {
		let mut aut = Nft::with_states(3, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.levels.set(1, 1);
		aut.aut.add_transition(0, 1, 1);
		aut.aut.add_transition(0, 2, 1);
		aut.aut.add_transition(1, 1, 2);
		aut.aut.add_transition(1, 2, 2);
		aut
	}

	fn multi_level_fixture() -> Nft {
		let mut aut = Nft::with_states(4, 3);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(3);
		aut.levels.set(1, 1);
		aut.levels.set(2, 2);
		aut.aut.add_transition(0, 1, 1);
		aut.aut.add_transition(1, 2, 2);
		aut.aut.add_transition(2, 3, 3);
		for symbol in 4..=5 {
			aut.aut.add_transition(0, symbol, 0);
		}
		aut
	}

	#[test]
	fn interval_jump_wildcard_and_projection_match_cpp() {
		for name in [
			"nftintv-print",
			"nftintv-words",
			"nftintv-member-correlated",
			"nftintv-member-uncorrelated",
			"nftintv-unwind",
			"nftintv-project-out-1",
			"nftintv-project-out-1-append",
			"nftintv-project-to-0",
			"nftintv-reduce",
			"nftintv-determinize",
			"nftintv-minimize",
			"nftintv-revert",
			"nftintv-trim",
			"nftintv-invert-levels",
			"nftintv-invert-levels-append",
		] {
			check_nft_fixture(spec(name), &jump_fixture());
		}
		check_nft_fixture(spec("nftintv-project-out-1"), &merge_fixture());
		check_nft_fixture(spec("nftintv-project-out-1-append"), &merge_fixture());
		check_nft_fixture(spec("nftintv-project-to-0"), &merge_fixture());
		let merged = projection::project_out(
			&NftIntv::from_nft(&merge_fixture()),
			&[1],
			JumpMode::RepeatSymbol,
		)
		.expect("one level remains");
		assert_eq!(merged.num_states(), 1);
		assert_eq!(
			merged.delta.state_post(0).entries()[0].interval,
			Interval::new(1, 8)
		);
	}

	#[test]
	fn three_level_jump_and_projection_match_cpp() {
		let aut = multi_level_fixture();
		for name in [
			"nftintv-print",
			"nftintv-words",
			"nftintv-unwind",
			"nftintv-project-out-1",
			"nftintv-project-out-1-append",
			"nftintv-project-to-0",
			"nftintv-insert-level",
			"nftintv-invert-levels",
			"nftintv-invert-levels-append",
			"nftintv-reduce",
		] {
			check_nft_fixture(spec(name), &aut);
		}
	}

	#[test]
	fn jump_regions_and_pending_epsilon_match_cpp_in_all_jump_modes() {
		fn check(lhs: &Nft, rhs: &Nft) {
			for name in [
				"nftintv-intersection",
				"nftintv-intersection-append",
				"nftintv-intersection-no-jump",
			] {
				let operation = spec(name);
				let mut cpp = vec![
					crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(lhs)).expect("lhs"),
					crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(rhs)).expect("rhs"),
				];
				let mut rust = vec![lhs.clone(), rhs.clone()];
				let cpp_canon = crate::canon_cpp((operation.cpp)(&mut cpp), &cpp, &rust);
				let rust_canon = crate::canon_rust((operation.rust)(&mut rust), &rust);
				assert_eq!(cpp_canon, rust_canon, "{name}");
			}
		}

		let mut lhs = NftIntv::with_levels(Levels {
			num_levels: 3,
			levels: vec![0, 1, 0],
		});
		lhs.initial.insert(0);
		lhs.final_.insert(2);
		lhs.add_transition(0, Interval::new(97, 102), 2);
		lhs.add_transition(0, Interval::new(98, 104), 1);
		lhs.add_transition(1, Interval::new(99, 107), 2);
		let mut rhs = NftIntv::with_levels(Levels {
			num_levels: 3,
			levels: vec![0, 1, 0, 2],
		});
		rhs.initial.insert(0);
		rhs.final_.insert(2);
		rhs.add_transition(0, Interval::new(100, 122), 1);
		rhs.add_transition(1, Interval::new(97, 101), 2);
		rhs.add_transition(0, Interval::new(101, 103), 3);
		rhs.add_symbol_transition(3, DONT_CARE, 2);
		check(&lhs.to_nft(), &rhs.to_nft());

		let mut lhs = NftIntv::with_levels(Levels {
			num_levels: 2,
			levels: vec![0, 0],
		});
		lhs.initial.insert(0);
		lhs.final_.insert(1);
		lhs.add_symbol_transition(0, EPSILON, 1);
		lhs.add_transition(0, Interval::new(97, 99), 1);
		let mut rhs = NftIntv::with_levels(Levels {
			num_levels: 2,
			levels: vec![0, 1, 0],
		});
		rhs.initial.insert(0);
		rhs.final_.insert(2);
		rhs.add_symbol_transition(0, EPSILON, 1);
		rhs.add_symbol_transition(1, 97, 2);
		rhs.add_symbol_transition(1, EPSILON, 2);
		check(&lhs.to_nft(), &rhs.to_nft());
	}

	#[test]
	fn multistep_paths_and_binary_operations_match_cpp() {
		let path = path_fixture();
		for name in [
			"nftintv-print",
			"nftintv-words",
			"nftintv-remove-epsilon",
			"nftintv-insert-level",
			"nftintv-complete",
			"nftintv-complement",
			"nftintv-apply-word",
		] {
			check_nft_fixture(spec(name), &path);
		}
		for name in [
			"nftintv-union",
			"nftintv-concatenate",
			"nftintv-concatenate-keep-epsilon",
			"nftintv-concatenate-custom-epsilon",
			"nftintv-intersection",
			"nftintv-compose",
			"nftintv-included",
			"nftintv-equivalent",
		] {
			let operation = spec(name);
			let mut cpp = vec![
				crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&path)).expect("lhs"),
				crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&path)).expect("rhs"),
			];
			let mut rust = vec![path.clone(), path.clone()];
			let cpp_canon = crate::canon_cpp((operation.cpp)(&mut cpp), &cpp, &rust);
			let rust_canon = crate::canon_rust((operation.rust)(&mut rust), &rust);
			assert_eq!(cpp_canon, rust_canon, "{name}");
		}
	}

	#[test]
	fn concatenation_with_epsilon_cycle_matches_cpp() {
		let mut aut = NftIntv::with_levels(Levels {
			num_levels: 2,
			levels: vec![0, 1, 0],
		});
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_symbol_transition(0, EPSILON, 0);
		aut.add_symbol_transition(0, 97, 1);
		aut.add_symbol_transition(1, 98, 2);
		let aut = aut.to_nft();
		for name in [
			"nftintv-concatenate",
			"nftintv-concatenate-keep-epsilon",
			"nftintv-concatenate-custom-epsilon",
		] {
			let operation = spec(name);
			let mut cpp = vec![
				crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&aut)).expect("lhs"),
				crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&aut)).expect("rhs"),
			];
			let mut rust = vec![aut.clone(), aut.clone()];
			let cpp_canon = crate::canon_cpp((operation.cpp)(&mut cpp), &cpp, &rust);
			let rust_canon = crate::canon_rust((operation.rust)(&mut rust), &rust);
			assert_eq!(cpp_canon, rust_canon, "{name}");
		}
	}

	/// A wide one-level label on level-zero states must not gain singleton classes: the C++ side keeps
	/// `[48,57]` whole, so the numbered forms differ when the partition overcuts jump labels.
	#[test]
	fn insert_level_partition_matches_cpp_on_wide_jump_label() {
		let mut aut = Nft::with_states(2, 1);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.levels.set(1, 0);
		for symbol in 48..=57 {
			aut.aut.add_transition(0, symbol, 0);
		}
		for symbol in 65..=70 {
			aut.aut.add_transition(0, symbol, 1);
		}
		check_nft_fixture(spec("nftintv-insert-level"), &aut);
	}

	/// Adjacent symbols with different target sets are separate interval entries; the DOT label of an
	/// edge they share must still print them as one range, as libmata does.
	#[test]
	fn dot_joins_contiguous_entries_of_one_edge() {
		let mut aut = Nft::with_states(3, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.levels.set(1, 1);
		aut.levels.set(2, 1);
		for symbol in [u32::from(b'o'), u32::from(b'p'), u32::from(b'q')] {
			aut.aut.add_transition(0, symbol, 1);
		}
		aut.aut.add_transition(0, u32::from(b'p'), 2);
		aut.aut.add_transition(1, u32::from(b'a'), 0);
		aut.aut.add_transition(2, u32::from(b'a'), 0);
		check_nft_fixture(spec("nftintv-dot"), &aut);
	}

	/// `nftintv-included` must keep C++'s antichains semantics when an operand uses EPSILON: EPSILON stays
	/// an ordinary letter there, so a word accepted only as a flat run of `smaller` that `bigger` cannot
	/// match letter-by-letter is a counterexample even when whole-round inclusion would include it.
	#[test]
	fn epsilon_words_use_antichains_inclusion() {
		// The word ('k', 'k') is accepted as a flat run by `smaller`; `bigger` only accepts it with a
		// leading EPSILON letter, so C++ antichains says not included while whole-round inclusion
		// (which removes EPSILON first) would include it.
		let smaller = {
			let mut aut = Nft::with_states(2, 2);
			aut.aut.initial.insert(0);
			aut.aut.final_.insert(1);
			aut.aut.add_transition(0, 107, 1);
			aut
		};
		let bigger = {
			let mut aut = Nft::with_states(3, 2);
			aut.aut.initial.insert(0);
			aut.aut.final_.insert(2);
			aut.aut.add_transition(0, EPSILON, 1);
			aut.aut.add_transition(1, 107, 2);
			aut
		};
		let operation = spec("nftintv-included");
		let mut cpp = vec![
			crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&smaller)).expect("lhs"),
			crate::cpp::CppNft::from_flat(&mata_core::flat::encode_nft(&bigger)).expect("rhs"),
		];
		let mut rust = vec![smaller.clone(), bigger.clone()];
		let cpp_canon = crate::canon_cpp((operation.cpp)(&mut cpp), &cpp, &rust);
		let rust_canon = crate::canon_rust((operation.rust)(&mut rust), &rust);
		assert_eq!(cpp_canon, rust_canon, "nftintv-included on EPSILON words");
		assert!(
			!inclusion::is_included(
				&NftIntv::from_nft(&smaller),
				&NftIntv::from_nft(&bigger),
				JumpMode::RepeatSymbol,
			)
			.expect("valid levels"),
			"a flat word of `smaller` rejected by `bigger` must reject inclusion"
		);
		// libmata's with-cex path also runs antichains, never naive whole-round inclusion.
		let (witness_included, witness) = inclusion::is_included_with_witness(
			&NftIntv::from_nft(&smaller),
			&NftIntv::from_nft(&bigger),
			JumpMode::RepeatSymbol,
		)
		.expect("valid levels");
		assert!(
			!witness_included,
			"the witness decision must agree with antichains"
		);
		assert!(
			witness.is_some(),
			"a counterexample run must accompany a negative decision"
		);
	}
}
