//! libstdc++'s `std::ranges::sort` (GCC 16 `bits/ranges_algo.h`): introsort with a final insertion sort.
//!
//! The regex writer sorts with ties whose order decides the numbering of new regexes, and so the printed
//! regex; a Rust sort would order the ties differently.

/// Elements at most this far apart are left to the final insertion sort.
const THRESHOLD: usize = 16;

/// Sorts `v` by `less` exactly as libstdc++'s `std::ranges::sort` permutes it.
pub(super) fn sort<T: Copy>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
	let n = v.len();
	if n == 0 {
		return;
	}
	let depth_limit = (usize::BITS - 1 - n.leading_zeros()) * 2;
	introsort_loop(v, 0, n, depth_limit, &mut less);
	final_insertion_sort(v, 0, n, &mut less);
}

fn introsort_loop<T: Copy>(
	v: &mut [T],
	first: usize,
	mut last: usize,
	mut depth_limit: u32,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	while last - first > THRESHOLD {
		if depth_limit == 0 {
			// `__partial_sort(first, last, last)`: the heap selection takes nothing beyond `last`.
			make_heap(v, first, last, less);
			sort_heap(v, first, last, less);
			return;
		}
		depth_limit -= 1;
		let cut = unguarded_partition_pivot(v, first, last, less);
		introsort_loop(v, cut, last, depth_limit, less);
		last = cut;
	}
}

fn move_median_to_first<T: Copy>(
	v: &mut [T],
	result: usize,
	a: usize,
	b: usize,
	c: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	let median = if less(&v[a], &v[b]) {
		if less(&v[b], &v[c]) {
			b
		} else if less(&v[a], &v[c]) {
			c
		} else {
			a
		}
	} else if less(&v[a], &v[c]) {
		a
	} else if less(&v[b], &v[c]) {
		c
	} else {
		b
	};
	v.swap(result, median);
}

fn unguarded_partition<T: Copy>(
	v: &mut [T],
	mut first: usize,
	mut last: usize,
	pivot: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) -> usize {
	loop {
		while less(&v[first], &v[pivot]) {
			first += 1;
		}
		last -= 1;
		while less(&v[pivot], &v[last]) {
			last -= 1;
		}
		if first >= last {
			return first;
		}
		v.swap(first, last);
		first += 1;
	}
}

fn unguarded_partition_pivot<T: Copy>(
	v: &mut [T],
	first: usize,
	last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) -> usize {
	let mid = first + (last - first) / 2;
	move_median_to_first(v, first, first + 1, mid, last - 1, less);
	unguarded_partition(v, first + 1, last, first, less)
}

fn unguarded_linear_insert<T: Copy>(
	v: &mut [T],
	mut last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	let value = v[last];
	let mut next = last - 1;
	while less(&value, &v[next]) {
		v[last] = v[next];
		last = next;
		next = next.wrapping_sub(1);
	}
	v[last] = value;
}

fn insertion_sort<T: Copy>(
	v: &mut [T],
	first: usize,
	last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	if first == last {
		return;
	}
	for i in first + 1..last {
		if less(&v[i], &v[first]) {
			let value = v[i];
			v.copy_within(first..i, first + 1);
			v[first] = value;
		} else {
			unguarded_linear_insert(v, i, less);
		}
	}
}

fn final_insertion_sort<T: Copy>(
	v: &mut [T],
	first: usize,
	last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	if last - first > THRESHOLD {
		insertion_sort(v, first, first + THRESHOLD, less);
		for i in first + THRESHOLD..last {
			unguarded_linear_insert(v, i, less);
		}
	} else {
		insertion_sort(v, first, last, less);
	}
}

fn push_heap<T: Copy>(
	v: &mut [T],
	first: usize,
	mut hole: usize,
	top: usize,
	value: T,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	// C++'s signed `(hole - 1) / 2` is 0 for a hole at 0.
	let mut parent = hole.saturating_sub(1) / 2;
	while hole > top && less(&v[first + parent], &value) {
		v[first + hole] = v[first + parent];
		hole = parent;
		parent = hole.saturating_sub(1) / 2;
	}
	v[first + hole] = value;
}

fn adjust_heap<T: Copy>(
	v: &mut [T],
	first: usize,
	mut hole: usize,
	len: usize,
	value: T,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	let top = hole;
	let mut second = hole;
	while second < (len - 1) / 2 {
		second = 2 * (second + 1);
		if less(&v[first + second], &v[first + second - 1]) {
			second -= 1;
		}
		v[first + hole] = v[first + second];
		hole = second;
	}
	if len & 1 == 0 && second == (len - 2) / 2 {
		second = 2 * (second + 1);
		v[first + hole] = v[first + second - 1];
		hole = second - 1;
	}
	push_heap(v, first, hole, top, value, less);
}

fn make_heap<T: Copy>(
	v: &mut [T],
	first: usize,
	last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	let len = last - first;
	if len < 2 {
		return;
	}
	let mut parent = (len - 2) / 2;
	loop {
		let value = v[first + parent];
		adjust_heap(v, first, parent, len, value, less);
		if parent == 0 {
			return;
		}
		parent -= 1;
	}
}

fn sort_heap<T: Copy>(
	v: &mut [T],
	first: usize,
	mut last: usize,
	less: &mut impl FnMut(&T, &T) -> bool,
) {
	while last - first > 1 {
		last -= 1;
		// `__pop_heap(first, last, last)`.
		let value = v[last];
		v[last] = v[first];
		adjust_heap(v, first, 0, last - first, value, less);
	}
}

#[cfg(test)]
mod tests {
	use super::sort;

	/// Sorts `keys` paired with their positions by the key alone, and returns the positions.
	fn permutation(keys: &[u32]) -> Vec<u32> {
		let mut pairs: Vec<(u32, u32)> = keys.iter().copied().zip(0..).collect();
		sort(&mut pairs, |lhs, rhs| lhs.0 < rhs.0);
		pairs.into_iter().map(|(_, position)| position).collect()
	}

	#[test]
	fn small_ranges_keep_ties_in_order() {
		assert_eq!(permutation(&[2, 1, 2, 1, 0]), [4, 1, 3, 0, 2]);
	}

	/// The permutations libstdc++ 16 makes of ties, beyond the final insertion sort alone.
	#[test]
	fn orders_ties_as_libstdcxx() {
		let mut state: u64 = 7;
		let keys: Vec<u32> = (0..40)
			.map(|_| {
				state = state
					.wrapping_mul(6_364_136_223_846_793_005)
					.wrapping_add(1_442_695_040_888_963_407);
				((state >> 33) % 4) as u32
			})
			.collect();
		assert_eq!(
			permutation(&keys),
			[
				20, 39, 38, 30, 29, 26, 25, 18, 13, 12, 7, 6, 34, 2, 14, 31, 16, 3, 36, 4, 21, 28,
				27, 24, 22, 32, 23, 0, 15, 9, 35, 1, 37, 10, 33, 5, 19, 17, 8, 11
			]
		);
		let keys: Vec<u32> = (0..2000).map(|i| (i * 7919) % 3).collect();
		let hash = permutation(&keys)
			.into_iter()
			.fold(0_u64, |hash, position| {
				hash.wrapping_mul(1_000_003)
					.wrapping_add(u64::from(position))
			});
		assert_eq!(hash, 16_514_728_633_513_960_940);
	}

	#[test]
	fn sorts_every_length_like_a_reference() {
		for n in 0..200_u32 {
			let keys: Vec<u32> = (0..n).map(|i| (i * 7919 + 13) % 11).collect();
			let mut sorted = keys.clone();
			sort(&mut sorted, |lhs, rhs| lhs < rhs);
			let mut expected = keys;
			expected.sort_unstable();
			assert_eq!(sorted, expected);
		}
	}
}
