use std::fmt::{Display, Write};

use mata_core::Nfa;
use mata_core::utils::{ClosedSet, ClosedSetType, TwoDimensionalMap};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppText, RawNfa, RawText};

unsafe extern "C" {
	fn mcb_utils_closed_sets(aut: *const RawNfa) -> *mut RawText;
	fn mcb_utils_pair_map(aut: *const RawNfa, mode: u32) -> *mut RawText;
}

fn cpp_closed_sets(auts: &mut [CppNfa]) -> CppOut {
	// SAFETY: the NFA is alive, and the glue returns an owning string.
	let text = unsafe { mcb_utils_closed_sets(auts[0].as_ptr()) };
	CppOut::Text(Ok(CppText::from_raw(text).expect("libmata threw")))
}

fn cpp_pair_map<const MODE: u32>(auts: &mut [CppNfa]) -> CppOut {
	// SAFETY: the NFA is alive, and the glue returns an owning string.
	let text = unsafe { mcb_utils_pair_map(auts[0].as_ptr(), MODE) };
	CppOut::Text(Ok(CppText::from_raw(text).expect("libmata threw")))
}

fn append_result<T: Display, E: Display>(out: &mut String, result: Result<T, E>) {
	match result {
		Ok(value) => writeln!(out, "{value}").unwrap(),
		Err(err) => writeln!(out, "! {err}").unwrap(),
	}
}

fn rust_closed_sets(auts: &mut [Nfa]) -> RustOut {
	use ClosedSetType::{Downward, Upward};
	let aut = &auts[0];
	let mut out = String::new();
	let node = |states: &[u32]| {
		states
			.iter()
			.take(8)
			.map(|state| state % 8)
			.collect::<Vec<_>>()
	};
	let queries = [node(aut.initial.as_slice()), node(aut.final_.as_slice())];
	let outside = [8, aut.num_states() as u32 % 8];
	for kind in [Upward, Downward] {
		let mut left = ClosedSet::new(kind, 0, 7).unwrap();
		let mut right = left.clone();
		for edge in aut.delta.transitions().take(64) {
			left.insert(vec![edge.source % 8, edge.target % 8]).unwrap();
			right
				.insert(vec![edge.symbol % 8, edge.target % 8])
				.unwrap();
		}
		write!(out, "{left}{right}").unwrap();
		for query in queries
			.iter()
			.map(Vec::as_slice)
			.chain([outside.as_slice()])
		{
			writeln!(
				out,
				"{} {} {}",
				left.in_interval(query),
				left.contains(query),
				right.contains(query)
			)
			.unwrap();
		}
		if !queries[0].is_empty() {
			left.insert(queries[0].clone()).unwrap();
		}
		if !queries[1].is_empty() {
			right.insert(queries[1].clone()).unwrap();
		}
		let union = left.set_union(&right).unwrap();
		let intersection = left.intersection(&right).unwrap();
		writeln!(
			out,
			"{} {} {} {}",
			left == right,
			left.is_subset_of(&right).unwrap(),
			left.is_superset_of(&right).unwrap(),
			union.contains_all(&queries)
		)
		.unwrap();
		let other_kind = union.complement();
		write!(
			out,
			"{left}{right}{union}{intersection}{other_kind}{}",
			intersection.complement()
		)
		.unwrap();
		let different_carrier = ClosedSet::new(kind, 1, 7).unwrap();
		append_result(&mut out, left.is_subset_of(&different_carrier));
		append_result(&mut out, left.set_union(&other_kind));
		append_result(&mut out, left.intersection(&different_carrier));
		append_result(&mut out, left.insert_value(8).map(|()| "ok"));
		write!(out, "{left}").unwrap();
	}
	let full = ClosedSet::from_node(Upward, 0, 0, Vec::new()).unwrap();
	let empty = ClosedSet::new(Upward, 0, 0).unwrap();
	write!(
		out,
		"{full}{empty}{}{}",
		full.complement(),
		empty.complement()
	)
	.unwrap();
	append_result(&mut out, ClosedSet::new(Downward, 2, 1));
	RustOut::Text(Ok(out))
}

fn rust_pair_map<const LIMIT: usize>(auts: &mut [Nfa]) -> RustOut {
	let aut = &auts[0];
	let mut map = TwoDimensionalMap::<u32, true, LIMIT>::new(8, 64).unwrap();
	let mut out = String::new();
	let row = aut.num_states() as u32 % 8;
	for i in 0..24 {
		let col = (row + 2 * i) % 64;
		let value = 2 * i;
		let (stored, inserted) = map.insert_if_absent(row, col, value).unwrap();
		writeln!(out, "{stored} {inserted}").unwrap();
	}
	for (i, edge) in aut.delta.transitions().take(64).enumerate() {
		let first = edge.source % 8;
		let second = edge.target % 64;
		let value = i as u32 + 64;
		let (stored, inserted) = map.insert_if_absent(first, second, value).unwrap();
		writeln!(out, "{stored} {inserted}").unwrap();
		map.insert(first, second, value).unwrap();
		writeln!(
			out,
			"{} {} {}",
			map.get(first, second).unwrap(),
			map.get_first_inverted(value).unwrap(),
			map.get_second_inverted(value).unwrap()
		)
		.unwrap();
	}
	map.insert((row + 1) % 8, row, 0).unwrap();
	for i in 0..24 {
		writeln!(
			out,
			"{} {}",
			map.get(row, (row + 2 * i) % 64).unwrap(),
			map.get(row, (row + 2 * i + 1) % 64).unwrap()
		)
		.unwrap();
	}
	for value in [0, 1, 46, 128] {
		append_result(&mut out, map.get_first_inverted(value));
		append_result(&mut out, map.get_second_inverted(value));
	}
	append_result(&mut out, map.get(8, row));
	append_result(&mut out, map.insert(0, 64, 0).map(|()| "ok"));
	append_result(&mut out, map.get((row + 1) % 8, row));

	let mut narrow = TwoDimensionalMap::<u8, true, 12>::new(3, 4).unwrap();
	narrow.insert(2, 3, 254).unwrap();
	append_result(&mut out, narrow.insert(2, 3, u8::MAX).map(|()| "ok"));
	append_result(&mut out, narrow.get(2, 3));
	let empty = TwoDimensionalMap::<u8>::new(3, 0).unwrap();
	append_result(&mut out, empty.get(0, 0));
	if cfg!(target_pointer_width = "64") {
		let size = usize::MAX / 3 + 1;
		append_result(
			&mut out,
			TwoDimensionalMap::<u64, false, 1>::new(size, 3).map(|_| "ok"),
		);
	}
	RustOut::Text(Ok(out))
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "utils_closed_sets",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_closed_sets,
			rust: rust_closed_sets,
		},
		OpSpec {
			name: "utils_pair_map_matrix",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_pair_map::<0>,
			rust: rust_pair_map::<200_000_000>,
		},
		OpSpec {
			name: "utils_pair_map_sparse",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_pair_map::<1>,
			rust: rust_pair_map::<512>,
		},
		OpSpec {
			name: "utils_pair_map_hash",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: cpp_pair_map::<2>,
			rust: rust_pair_map::<1>,
		},
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn explicit_nfa_fixtures_match_libmata() {
		let mut seed = Nfa::with_states(11);
		seed.initial = [9, 0, 4].into_iter().collect();
		seed.final_ = [7, 3, 2].into_iter().collect();
		for (source, symbol, target) in [
			(0, 9, 5),
			(0, 7, 5),
			(3, 5, 6),
			(9, 3, 4),
			(10, u32::MAX, 1),
		] {
			seed.add_transition(source, symbol, target);
		}
		let mut dense = Nfa::with_states(15);
		for target in 1..15 {
			for symbol in 0..6 {
				dense.add_transition(0, symbol, target);
			}
		}
		for aut in [Nfa::default(), seed, dense] {
			for spec in specs() {
				let mut cpp =
					vec![CppNfa::from_flat(&mata_core::flat::encode(&aut)).expect("valid fixture")];
				let mut rust = vec![aut.clone()];
				let gold = crate::canon_cpp((spec.cpp)(&mut cpp), &cpp, &rust);
				let result = crate::canon_rust((spec.rust)(&mut rust), &rust);
				assert_eq!(gold, result, "{}", spec.name);
			}
		}
	}
}
