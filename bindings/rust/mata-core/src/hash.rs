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
