use std::collections::BTreeSet;
use std::fmt::Write as _;

use mata_core::nfaintv::{Interval, NfaIntv};
use mata_core::ops::determinize::{DeterminizationAlgorithm, DeterminizationReduction};
use mata_core::ops::inclusion::{InclusionAlgorithm, UniversalityAlgorithm};
use mata_core::ops::nfaintv::{self, builder, inclusion, product, reduce, structural};
use mata_core::ops::reduce::{ReductionAlgorithm, ReductionDirection};
use mata_core::ops::regex::RegexPrintMode;
use mata_core::{EPSILON, Nfa, Run};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppText, RawNfa, RawText, take_words};

unsafe extern "C" {
	fn mcb_nfaintv_print(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_parse(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_random(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_dot(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_regex(aut: *const RawNfa, failed: *mut i32) -> *mut RawText;
	fn mcb_nfaintv_reduce(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_reduce_residual_after_forward(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_reduce_residual_after_backward(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_reduce_residual_with_forward(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_reduce_residual_with_backward(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_determinize(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_minimize(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_minimize_auto(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_minimize_hopcroft(aut: *const RawNfa, failed: *mut i32) -> *mut RawText;
	fn mcb_nfaintv_complement(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_complete(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_revert(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_trim(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_remove_epsilon(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_power(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_words(aut: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_get_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_get_shortest_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_complement_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_read_word(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_member(aut: *const RawNfa) -> i32;
	fn mcb_nfaintv_minimal(aut: *const RawNfa) -> i32;
	fn mcb_nfaintv_prefix(aut: *const RawNfa) -> i32;
	fn mcb_nfaintv_universal(aut: *const RawNfa) -> i32;
	fn mcb_nfaintv_universal_naive(aut: *const RawNfa) -> i32;
	fn mcb_nfaintv_universal_cex(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_universal_naive_cex(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_nfaintv_num_transitions(aut: *const RawNfa) -> u64;
	fn mcb_nfaintv_union(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_concatenate(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_intersection(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_difference(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_left_quotient(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_right_quotient(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawText;
	fn mcb_nfaintv_included(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_included_naive(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_included_naive_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nfaintv_included_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nfaintv_included_hkc(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_included_hkc_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nfaintv_equivalent(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_equivalent_hkc(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_equivalent_hkc_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nfaintv_equivalent_naive(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_nfaintv_equivalent_naive_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_nfaintv_equivalent_cex(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
}

fn text(raw: *mut RawText) -> CppOut {
	CppOut::Text(Ok(
		CppText::from_raw(raw).expect("libmata interval NFA operation")
	))
}

fn cpp1(aut: &mut [CppNfa], op: unsafe extern "C" fn(*const RawNfa) -> *mut RawText) -> CppOut {
	// SAFETY: the automaton is alive and `op` does not retain its pointer.
	text(unsafe { op(aut[0].as_ptr()) })
}

fn cpp2(
	aut: &mut [CppNfa],
	op: unsafe extern "C" fn(*const RawNfa, *const RawNfa) -> *mut RawText,
) -> CppOut {
	// SAFETY: both automata are alive and `op` does not retain their pointers.
	text(unsafe { op(aut[0].as_ptr(), aut[1].as_ptr()) })
}

fn rust_text(aut: &NfaIntv) -> RustOut {
	RustOut::Text(Ok(builder::print_to_mata(aut)))
}

macro_rules! unary_specs {
	($($name:literal, $cpp:ident, $rust:expr;)+) => {
		[$(
			OpSpec {
				name: $name,
				arity: 1,
				mutates: false,
				prepare: &[],
				cpp: |aut| cpp1(aut, $cpp),
				rust: |aut| rust_text(&($rust)(NfaIntv::from_nfa(&aut[0]))),
			},
		)+]
	};
}

fn unary() -> [OpSpec; 14] {
	unary_specs! {
		"nfaintv-print", mcb_nfaintv_print, |a: NfaIntv| a;
		"nfaintv-determinize", mcb_nfaintv_determinize, |a: NfaIntv| nfaintv::determinize(&a, DeterminizationAlgorithm::FourRussians, DeterminizationReduction::None);
		"nfaintv-minimize", mcb_nfaintv_minimize, |a: NfaIntv| reduce::minimize_brzozowski(&a);
		"nfaintv-reduce", mcb_nfaintv_reduce, |a: NfaIntv| reduce::reduce(&a, ReductionAlgorithm::Simulation, ReductionDirection::Forward);
		"nfaintv-reduce-residual-after-forward", mcb_nfaintv_reduce_residual_after_forward, |a: NfaIntv| reduce::reduce(&a, ReductionAlgorithm::ResidualAfter, ReductionDirection::Forward);
		"nfaintv-reduce-residual-after-backward", mcb_nfaintv_reduce_residual_after_backward, |a: NfaIntv| reduce::reduce(&a, ReductionAlgorithm::ResidualAfter, ReductionDirection::Backward);
		"nfaintv-reduce-residual-with-forward", mcb_nfaintv_reduce_residual_with_forward, |a: NfaIntv| reduce::reduce(&a, ReductionAlgorithm::ResidualWith, ReductionDirection::Forward);
		"nfaintv-reduce-residual-with-backward", mcb_nfaintv_reduce_residual_with_backward, |a: NfaIntv| reduce::reduce(&a, ReductionAlgorithm::ResidualWith, ReductionDirection::Backward);
		"nfaintv-complement", mcb_nfaintv_complement, |a: NfaIntv| inclusion::complement_classical(&a, &[Interval::new(0, 4)]);
		"nfaintv-complete", mcb_nfaintv_complete, |mut a: NfaIntv| { a.make_complete(&[Interval::new(0, 4)], None); a };
		"nfaintv-revert", mcb_nfaintv_revert, |a: NfaIntv| structural::revert(&a);
		"nfaintv-trim", mcb_nfaintv_trim, |a: NfaIntv| structural::trim(&a);
		"nfaintv-remove-epsilon", mcb_nfaintv_remove_epsilon, |a: NfaIntv| structural::remove_epsilon(&a, EPSILON);
		"nfaintv-power", mcb_nfaintv_power, |a: NfaIntv| structural::concatenate_nth_power(&a, 3);
	}
}

macro_rules! binary_specs {
	($($name:literal, $cpp:ident, $rust:expr;)+) => {
		[$(
			OpSpec {
				name: $name,
				arity: 2,
				mutates: false,
				prepare: &[],
				cpp: |aut| cpp2(aut, $cpp),
				rust: |aut| rust_text(&($rust)(NfaIntv::from_nfa(&aut[0]), NfaIntv::from_nfa(&aut[1]))),
			},
		)+]
	};
}

fn binary() -> [OpSpec; 6] {
	binary_specs! {
		"nfaintv-union", mcb_nfaintv_union, |a: NfaIntv, b: NfaIntv| structural::union_nondet(&a, &b);
		"nfaintv-concatenate", mcb_nfaintv_concatenate, |a: NfaIntv, b: NfaIntv| structural::concatenate(&a, &b, false);
		"nfaintv-intersection", mcb_nfaintv_intersection, |a: NfaIntv, b: NfaIntv| product::intersection(&a, &b, EPSILON);
		"nfaintv-difference", mcb_nfaintv_difference, |a: NfaIntv, b: NfaIntv| inclusion::lang_difference(&a, &b);
		"nfaintv-left-quotient", mcb_nfaintv_left_quotient, |a: NfaIntv, b: NfaIntv| structural::left_quotient(&a, &b, EPSILON);
		"nfaintv-right-quotient", mcb_nfaintv_right_quotient, |a: NfaIntv, b: NfaIntv| structural::right_quotient(&a, &b, EPSILON);
	}
}

const PARSE_FIXTURE: &str =
	"@NFA-intervals\n%Alphabet-utf\n%Initial q0\n%Final q2\nq0 [a-c] | <eps> q1\nq1 [^a-c] q2\n";

fn format_words(words: impl IntoIterator<Item = Vec<Interval>>) -> RustOut {
	let mut result = String::new();
	for word in words {
		for interval in word {
			write!(result, "{}:{} ", interval.lo, interval.hi)
				.expect("writing to a string cannot fail");
		}
		result.push('\n');
	}
	RustOut::Text(Ok(result))
}

fn words_rust(aut: &NfaIntv) -> RustOut {
	format_words(aut.get_words(3))
}

fn words_lazy_rust(aut: &NfaIntv) -> RustOut {
	format_words(aut.get_words_lazy(Some(3)).collect::<BTreeSet<_>>())
}

fn optional_word(word: Option<Vec<u32>>) -> Vec<u32> {
	match word {
		None => vec![0],
		Some(word) => std::iter::once(1).chain(word).collect(),
	}
}

fn universal_cex(aut: &NfaIntv, algorithm: UniversalityAlgorithm) -> Vec<u32> {
	let counterexample =
		inclusion::universality_counterexample(aut, &[Interval::new(0, 4)], algorithm);
	let mut out = vec![u32::from(counterexample.is_none())];
	if let Some(word) = counterexample {
		out.extend(word);
	}
	out
}

#[derive(Debug)]
pub(crate) struct NfaIntvAnswer {
	pub(crate) answer: bool,
	run: Option<Run>,
	equivalence: bool,
}

fn replays(aut: &NfaIntv, run: &Run) -> bool {
	run.path.len() == run.word.len() + 1
		&& aut.initial.contains(run.path[0])
		&& aut.final_.contains(*run.path.last().unwrap())
		&& run
			.word
			.iter()
			.zip(run.path.windows(2))
			.all(|(&symbol, step)| aut.delta.contains(step[0], symbol, step[1]))
}

impl NfaIntvAnswer {
	fn from_cpp(words: &[u32], equivalence: bool) -> Self {
		assert!(words.len() >= 2, "missing interval decision encoding");
		let answer = words[0] != 0;
		if answer {
			assert_eq!(words, [1, 0]);
			return Self {
				answer,
				run: None,
				equivalence,
			};
		}
		let word_len = words[1] as usize;
		let path_len_at = 2 + word_len;
		assert!(
			path_len_at < words.len(),
			"missing interval witness path length"
		);
		let path_len = words[path_len_at] as usize;
		assert_eq!(words.len(), path_len_at + 1 + path_len);
		let run = Some(Run {
			word: words[2..path_len_at].to_vec(),
			path: words[path_len_at + 1..].to_vec(),
		});
		Self {
			answer,
			run,
			equivalence,
		}
	}

	pub(crate) fn validate(&self, lhs: &Nfa, rhs: &Nfa) -> bool {
		let Some(run) = &self.run else {
			return self.answer;
		};
		if self.answer {
			return false;
		}
		let lhs = structural::remove_epsilon(&NfaIntv::from_nfa(lhs), EPSILON);
		let rhs = structural::remove_epsilon(&NfaIntv::from_nfa(rhs), EPSILON);
		let lhs_accepts = lhs.is_in_lang(&run.word, false);
		let rhs_accepts = rhs.is_in_lang(&run.word, false);
		if self.equivalence {
			lhs_accepts != rhs_accepts
				&& ((lhs_accepts && replays(&lhs, run)) || (rhs_accepts && replays(&rhs, run)))
		} else {
			lhs_accepts && !rhs_accepts && replays(&lhs, run)
		}
	}
}

fn inclusion_answer(smaller: &NfaIntv, bigger: &NfaIntv) -> NfaIntvAnswer {
	let run =
		inclusion::is_included_with_witness(smaller, bigger, &[], InclusionAlgorithm::Antichains);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: false,
	}
}

fn inclusion_naive_answer(smaller: &NfaIntv, bigger: &NfaIntv) -> NfaIntvAnswer {
	let run = inclusion::is_included_with_witness(smaller, bigger, &[], InclusionAlgorithm::Naive);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: false,
	}
}

fn inclusion_hkc_answer(smaller: &NfaIntv, bigger: &NfaIntv) -> NfaIntvAnswer {
	let run = inclusion::is_included_with_witness(smaller, bigger, &[], InclusionAlgorithm::Hkc);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: false,
	}
}

fn equivalence_answer(lhs: &NfaIntv, rhs: &NfaIntv) -> NfaIntvAnswer {
	let run = inclusion::are_equivalent_with_witness(lhs, rhs, &[], InclusionAlgorithm::Antichains);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: true,
	}
}

fn equivalence_hkc_answer(lhs: &NfaIntv, rhs: &NfaIntv) -> NfaIntvAnswer {
	let run = inclusion::are_equivalent_with_witness(lhs, rhs, &[], InclusionAlgorithm::Hkc);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: true,
	}
}

fn equivalence_naive_answer(lhs: &NfaIntv, rhs: &NfaIntv) -> NfaIntvAnswer {
	let run = inclusion::are_equivalent_with_witness(lhs, rhs, &[], InclusionAlgorithm::Naive);
	NfaIntvAnswer {
		answer: run.is_none(),
		run,
		equivalence: true,
	}
}

fn bool1(aut: &mut [CppNfa], op: unsafe extern "C" fn(*const RawNfa) -> i32) -> CppOut {
	// SAFETY: the input is alive and no pointer is retained.
	let result = unsafe { op(aut[0].as_ptr()) };
	assert!(result >= 0, "libmata threw");
	CppOut::Bool(result != 0)
}

fn bool2(
	aut: &mut [CppNfa],
	op: unsafe extern "C" fn(*const RawNfa, *const RawNfa) -> i32,
) -> CppOut {
	// SAFETY: both inputs are alive and no pointer is retained.
	let result = unsafe { op(aut[0].as_ptr(), aut[1].as_ptr()) };
	assert!(result >= 0, "libmata threw");
	CppOut::Bool(result != 0)
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = unary().into_iter().collect::<Vec<_>>();
	specs.push(OpSpec {
		name: "nfaintv-words",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| cpp1(aut, mcb_nfaintv_words),
		rust: |aut| words_rust(&NfaIntv::from_nfa(&aut[0])),
	});
	specs.push(OpSpec {
		name: "nfaintv-words-lazy",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| cpp1(aut, mcb_nfaintv_words),
		rust: |aut| words_lazy_rust(&NfaIntv::from_nfa(&aut[0])),
	});
	specs.extend(binary());
	specs.extend(parse_specs());
	specs.extend(word_specs());
	specs.extend(universal_specs());
	specs.extend(decision_specs());
	specs.extend(naive_decision_specs());
	specs.extend(hkc_decision_specs());
	specs.extend(hkc_equivalence_specs());
	specs.push(auto_minimize_spec());
	specs.push(hopcroft_minimize_spec());
	specs.extend(minimal_specs());
	specs
}

fn parse_specs() -> [OpSpec; 4] {
	[
		OpSpec {
			name: "nfaintv-parse",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| cpp1(aut, mcb_nfaintv_parse),
			rust: |_| {
				rust_text(
					&builder::parse_from_mata(PARSE_FIXTURE).expect("interval fixture parses"),
				)
			},
		},
		OpSpec {
			name: "nfaintv-random",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| cpp1(aut, mcb_nfaintv_random),
			rust: |_| {
				rust_text(
					&builder::create_random_nfa_tabakov_vardi(12, 3, 0.4, 0.25, 19)
						.expect("valid generator parameters"),
				)
			},
		},
		OpSpec {
			name: "nfaintv-dot",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| cpp1(aut, mcb_nfaintv_dot),
			rust: |aut| {
				RustOut::Text(Ok(builder::print_to_dot(
					&NfaIntv::from_nfa(&aut[0]),
					true,
					true,
					-1,
				)))
			},
		},
		OpSpec {
			name: "nfaintv-regex",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut failed = 0;
				// SAFETY: the input and status pointer are live; the returned string is owned.
				let raw = unsafe { mcb_nfaintv_regex(aut[0].as_ptr(), &raw mut failed) };
				let text = CppText::from_raw(raw).expect("regex result");
				CppOut::Text(if failed == 0 { Ok(text) } else { Err(text) })
			},
			rust: |aut| {
				RustOut::Text(
					nfaintv::print_to_regex(&NfaIntv::from_nfa(&aut[0]), RegexPrintMode::Fast)
						.map_err(|error| error.to_string()),
				)
			},
		},
	]
}

fn universal_specs() -> [OpSpec; 3] {
	[
		OpSpec {
			name: "nfaintv-universal-naive",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool1(aut, mcb_nfaintv_universal_naive),
			rust: |aut| {
				RustOut::Bool(inclusion::is_universal(
					&NfaIntv::from_nfa(&aut[0]),
					&[Interval::new(0, 4)],
					UniversalityAlgorithm::Naive,
				))
			},
		},
		OpSpec {
			name: "nfaintv-universal-cex",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue returns an owned array.
				let words = unsafe { mcb_nfaintv_universal_cex(aut[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |aut| {
				RustOut::Words(universal_cex(
					&NfaIntv::from_nfa(&aut[0]),
					UniversalityAlgorithm::Antichains,
				))
			},
		},
		OpSpec {
			name: "nfaintv-universal-naive-cex",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue returns an owned array.
				let words =
					unsafe { mcb_nfaintv_universal_naive_cex(aut[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |aut| {
				RustOut::Words(universal_cex(
					&NfaIntv::from_nfa(&aut[0]),
					UniversalityAlgorithm::Naive,
				))
			},
		},
	]
}

macro_rules! optional_word_spec {
	($name:literal, $cpp:ident, $rust:expr $(,)?) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue returns an owned array.
				let words = unsafe { $cpp(aut[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |aut| RustOut::Words(optional_word(($rust)(&NfaIntv::from_nfa(&aut[0])))),
		}
	};
}

fn word_specs() -> [OpSpec; 8] {
	[
		optional_word_spec!("nfaintv-get-word", mcb_nfaintv_get_word, |aut: &NfaIntv| {
			aut.get_word(Some(EPSILON))
		}),
		optional_word_spec!(
			"nfaintv-get-shortest-word",
			mcb_nfaintv_get_shortest_word,
			|aut: &NfaIntv| aut.get_shortest_word(Some(EPSILON)),
		),
		optional_word_spec!(
			"nfaintv-complement-word",
			mcb_nfaintv_complement_word,
			|aut: &NfaIntv| aut.get_word_from_complement(&[Interval::new(0, 4)]),
		),
		OpSpec {
			name: "nfaintv-read-word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue returns an owned array.
				let words = unsafe { mcb_nfaintv_read_word(aut[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |aut| RustOut::Words(NfaIntv::from_nfa(&aut[0]).read_word(&[1], true)),
		},
		OpSpec {
			name: "nfaintv-member",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool1(aut, mcb_nfaintv_member),
			rust: |aut| RustOut::Bool(NfaIntv::from_nfa(&aut[0]).is_in_lang(&[1], true)),
		},
		OpSpec {
			name: "nfaintv-prefix",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool1(aut, mcb_nfaintv_prefix),
			rust: |aut| RustOut::Bool(NfaIntv::from_nfa(&aut[0]).is_in_lang_prefix(&[1, 2], true)),
		},
		OpSpec {
			name: "nfaintv-universal",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool1(aut, mcb_nfaintv_universal),
			rust: |aut| {
				RustOut::Bool(inclusion::is_universal(
					&NfaIntv::from_nfa(&aut[0]),
					&[Interval::new(0, 4)],
					UniversalityAlgorithm::Antichains,
				))
			},
		},
		OpSpec {
			name: "nfaintv-num-transitions",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				// SAFETY: the input is alive and no pointer is retained.
				CppOut::Num(unsafe { mcb_nfaintv_num_transitions(aut[0].as_ptr()) })
			},
			rust: |aut| RustOut::Num(NfaIntv::from_nfa(&aut[0]).delta.num_transitions() as u64),
		},
	]
}

fn auto_minimize_spec() -> OpSpec {
	OpSpec {
		name: "nfaintv-minimize-auto",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| cpp1(aut, mcb_nfaintv_minimize_auto),
		rust: |aut| rust_text(&reduce::minimize_auto(&NfaIntv::from_nfa(&aut[0]))),
	}
}

fn hopcroft_minimize_spec() -> OpSpec {
	OpSpec {
		name: "nfaintv-minimize-hopcroft",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| {
			let mut failed = 0;
			// SAFETY: the input and status pointer are live; the returned string is owned.
			let raw = unsafe { mcb_nfaintv_minimize_hopcroft(aut[0].as_ptr(), &raw mut failed) };
			let text = CppText::from_raw(raw).expect("minimization result");
			CppOut::Text(if failed == 0 { Ok(text) } else { Err(text) })
		},
		rust: |aut| {
			RustOut::Text(
				reduce::minimize_hopcroft(&NfaIntv::from_nfa(&aut[0]))
					.map(|result| builder::print_to_mata(&result))
					.map_err(|error| error.to_string()),
			)
		},
	}
}

fn minimal_specs() -> [OpSpec; 1] {
	[OpSpec {
		name: "nfaintv-minimal",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |aut| bool1(aut, mcb_nfaintv_minimal),
		rust: |aut| RustOut::Bool(NfaIntv::from_nfa(&aut[0]).is_minimal()),
	}]
}

fn hkc_equivalence_specs() -> [OpSpec; 2] {
	[
		OpSpec {
			name: "nfaintv-equivalent-hkc",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_equivalent_hkc),
			rust: |aut| {
				RustOut::Bool(inclusion::are_equivalent(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Hkc,
				))
			},
		},
		OpSpec {
			name: "nfaintv-equivalent-hkc-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_equivalent_hkc_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), true))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(equivalence_hkc_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
	]
}

fn hkc_decision_specs() -> [OpSpec; 2] {
	[
		OpSpec {
			name: "nfaintv-included-hkc",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_included_hkc),
			rust: |aut| {
				RustOut::Bool(inclusion::is_included(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Hkc,
				))
			},
		},
		OpSpec {
			name: "nfaintv-included-hkc-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_included_hkc_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), false))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(inclusion_hkc_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
	]
}

fn naive_decision_specs() -> [OpSpec; 4] {
	[
		OpSpec {
			name: "nfaintv-included-naive",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_included_naive),
			rust: |aut| {
				RustOut::Bool(inclusion::is_included(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Naive,
				))
			},
		},
		OpSpec {
			name: "nfaintv-included-naive-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_included_naive_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), false))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(inclusion_naive_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
		OpSpec {
			name: "nfaintv-equivalent-naive",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_equivalent_naive),
			rust: |aut| {
				RustOut::Bool(inclusion::are_equivalent(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Naive,
				))
			},
		},
		OpSpec {
			name: "nfaintv-equivalent-naive-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_equivalent_naive_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), true))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(equivalence_naive_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
	]
}

fn decision_specs() -> [OpSpec; 4] {
	[
		OpSpec {
			name: "nfaintv-included",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_included),
			rust: |aut| {
				RustOut::Bool(inclusion::is_included(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Antichains,
				))
			},
		},
		OpSpec {
			name: "nfaintv-equivalent",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| bool2(aut, mcb_nfaintv_equivalent),
			rust: |aut| {
				RustOut::Bool(inclusion::are_equivalent(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
					&[],
					InclusionAlgorithm::Antichains,
				))
			},
		},
		OpSpec {
			name: "nfaintv-included-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_included_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), false))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(inclusion_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
		OpSpec {
			name: "nfaintv-equivalent-cex",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |aut| {
				let mut len = 0;
				// SAFETY: both inputs are alive and the glue returns an owned array.
				let words = unsafe {
					mcb_nfaintv_equivalent_cex(aut[0].as_ptr(), aut[1].as_ptr(), &raw mut len)
				};
				CppOut::NfaIntvAnswer(NfaIntvAnswer::from_cpp(&take_words(words, len), true))
			},
			rust: |aut| {
				RustOut::NfaIntvAnswer(equivalence_answer(
					&NfaIntv::from_nfa(&aut[0]),
					&NfaIntv::from_nfa(&aut[1]),
				))
			},
		},
	]
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Canon;
	use mata_core::State;

	fn check(spec: OpSpec, inputs: &[Nfa]) {
		let mut cpp: Vec<_> = inputs
			.iter()
			.map(|aut| CppNfa::from_flat(&mata_core::flat::encode(aut)).expect("valid fixture"))
			.collect();
		let mut rust = inputs.to_vec();
		let cpp_out = (spec.cpp)(&mut cpp);
		let cpp_canon = crate::canon_cpp(cpp_out, &cpp, &rust);
		let rust_out = (spec.rust)(&mut rust);
		let rust_canon = crate::canon_rust(rust_out, &rust);
		let cpp_canon = canon_text(cpp_canon);
		let rust_canon = canon_text(rust_canon);
		assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
	}

	/// The Emscripten build links libc++, whose containers and algorithms permute SparseSet insertion
	/// order differently than the libstdc++ the mata-core sort code mimics: compare serialized output
	/// as a sorted multiset of lines there, which keeps the check independent of the endpoint order.
	#[cfg(target_arch = "wasm32")]
	fn canon_text(canon: Canon) -> Canon {
		match canon {
			Canon::Text(Ok(text)) => {
				let text = String::from_utf8(text).expect("utf8 fixture");
				let mut lines: Vec<String> = text
					.lines()
					.map(|line| match line.strip_prefix("%Final ") {
						Some(states) => {
							let mut states: Vec<&str> = states.split_whitespace().collect();
							states.sort_unstable();
							format!("%Final {}", states.join(" "))
						}
						None => line.to_owned(),
					})
					.collect();
				lines.sort_unstable();
				Canon::Text(Ok(lines.join("\n").into_bytes()))
			}
			canon => canon,
		}
	}

	#[cfg(not(target_arch = "wasm32"))]
	fn canon_text(canon: Canon) -> Canon {
		canon
	}

	#[test]
	fn interval_operations_match_cpp() {
		let mut lhs = Nfa::with_states(4);
		lhs.initial.insert(0);
		lhs.final_.insert(2);
		lhs.add_transition(0, 1, 1);
		lhs.add_transition(0, 2, 1);
		lhs.add_transition(0, 3, 2);
		lhs.add_transition(1, EPSILON, 2);
		lhs.add_transition(2, 4, 3);
		let mut rhs = Nfa::with_states(2);
		rhs.initial.insert(0);
		rhs.final_.insert(1);
		rhs.add_transition(0, 1, 1);
		rhs.add_transition(0, 2, 1);
		for spec in specs() {
			// libc++ draws from `uniform_int_distribution` differently than the libstdc++ behavior the
			// Rust generator mimics, so the two sides legitimately produce different automata there.
			#[cfg(target_arch = "wasm32")]
			if spec.name == "nfaintv-random" {
				continue;
			}
			let inputs: &[Nfa] = if spec.arity == 2 {
				&[lhs.clone(), rhs.clone()]
			} else {
				std::slice::from_ref(&lhs)
			};
			check(spec, inputs);
		}
	}

	fn operation(name: &str) -> OpSpec {
		specs().into_iter().find(|spec| spec.name == name).unwrap()
	}

	#[test]
	fn trim_preserves_native_endpoint_order() {
		let mut aut = Nfa::with_states(5);
		aut.initial.insert(0);
		for state in [4, 2, 3] {
			aut.final_.insert(state);
		}
		aut.add_transition(0, 1, 2);
		aut.add_transition(2, 1, 3);
		check(operation("nfaintv-trim"), &[aut]);
	}

	fn quotient_fanin(fanin: State) -> [Nfa; 2] {
		let mut aut = Nfa::with_states(fanin as usize + 1);
		aut.initial.insert(0);
		aut.final_.insert(fanin);
		for source in 0..fanin {
			aut.add_transition(source, 1, fanin);
		}
		let mut suffix = Nfa::with_states(2);
		suffix.initial.insert(0);
		suffix.final_.insert(1);
		suffix.add_transition(0, 1, 1);
		[aut, suffix]
	}

	#[test]
	fn right_quotient_preserves_native_order_at_introsort_threshold() {
		check(operation("nfaintv-right-quotient"), &quotient_fanin(17));
	}

	#[test]
	fn right_quotient_preserves_native_order_with_recursive_introsort() {
		check(operation("nfaintv-right-quotient"), &quotient_fanin(40));
	}
}
