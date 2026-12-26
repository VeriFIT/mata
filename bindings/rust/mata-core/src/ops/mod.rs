//! Operations on automata, each a port of the libmata function its documentation names.

pub mod abstraction;
pub mod builder;
pub mod composite;
pub mod determinize;
pub mod four_russians;
pub mod inclusion;
pub mod lang_difference;
pub mod mata_parser;
pub mod mata_parser_stages;
pub mod minimize;
pub mod misc;
pub mod nfaintv;
pub mod nft_alphabet;
pub mod nft_builder;
pub mod nft_chain;
pub mod nft_complement;
pub mod nft_compose;
pub mod nft_compose_fast;
pub mod nft_compose_general;
pub mod nft_composition;
pub mod nft_determinize;
pub mod nft_inclusion;
mod nft_jump_subsets;
pub mod nft_levels;
pub mod nft_normalize;
pub mod nft_parser;
pub mod nft_parser_stages;
pub mod nft_product;
pub mod nft_projection;
pub mod nft_reduce;
pub mod nft_structural;
pub mod nft_word;
pub mod nftintv;
pub mod noodlification;
pub mod print;
pub mod product;
pub mod quotient;
pub mod reduce;
pub mod regex;
pub mod residual;
pub mod simulation;
pub mod strings;
pub mod structural;
pub mod ta;
pub mod utf8;
pub mod word;

/// Appends `len` ASCII characters, which `next` gives from the last one. They go straight into the spare capacity,
/// since copying a few of them from a buffer costs a `memcpy` call.
#[inline]
fn push_reversed_ascii(out: &mut String, len: usize, mut next: impl FnMut() -> u8) {
	// SAFETY: only complete ASCII characters are added.
	let bytes = unsafe { out.as_mut_vec() };
	bytes.reserve(len);
	for byte in bytes.spare_capacity_mut()[..len].iter_mut().rev() {
		let character = next();
		debug_assert!(character.is_ascii());
		byte.write(character);
	}
	// SAFETY: the loop above initialized the next `len` bytes, which are reserved.
	unsafe { bytes.set_len(bytes.len() + len) };
}

/// Appends `value` in lowercase hexadecimal without the `write!` formatting machinery.
pub(crate) fn push_hex(out: &mut String, mut value: u32) {
	const HEX: &[u8; 16] = b"0123456789abcdef";
	let len = value.checked_ilog2().map_or(1, |log| log / 4 + 1);
	push_reversed_ascii(out, len as usize, || {
		let digit = HEX[(value & 0xf) as usize];
		value >>= 4;
		digit
	});
}

/// Appends `value` in decimal without the `write!` formatting machinery.
pub(crate) fn push_u32(out: &mut String, mut value: u32) {
	let len = value.checked_ilog10().map_or(1, |log| log + 1);
	push_reversed_ascii(out, len as usize, || {
		let digit = b'0' + (value % 10) as u8;
		value /= 10;
		digit
	});
}
