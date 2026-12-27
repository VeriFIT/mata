//! libmata's hash of a set of states (`mata::utils::hash_range` with the identity `std::hash<State>`).

use crate::State;

/// The 64-bit mixer of `hash_range`.
#[inline(always)]
#[must_use]
pub fn hash_mix(mut m: u64) -> u64 {
	const MUL: u64 = 0x0e98_46af_9b1a_615d;
	m ^= m >> 32;
	m = m.wrapping_mul(MUL);
	m ^= m >> 32;
	m = m.wrapping_mul(MUL);
	m ^= m >> 28;
	m
}

/// The hash of the sequence `states`.
#[inline]
#[must_use]
pub fn hash_range(states: &[State]) -> u64 {
	let mut acc: u64 = 0xcbf2_9ce4_8422_2325;
	for &state in states {
		acc = hash_mix(
			acc.wrapping_add(0x9e37_79b9_7f4a_7c15)
				.wrapping_add(u64::from(state)),
		);
	}
	acc
}

/// Whether two sequences are equal, without comparing the bytes of empty ones: the storage of an empty vector is a
/// dangling pointer, for which an AVX-512 `memcmp` of no bytes takes over 100 ns (glibc 2.44 on AMD Zen 4).
#[inline]
#[must_use]
pub(crate) fn equal_sequences<T: PartialEq>(lhs: &[T], rhs: &[T]) -> bool {
	lhs.len() == rhs.len() && (lhs.is_empty() || lhs == rhs)
}
