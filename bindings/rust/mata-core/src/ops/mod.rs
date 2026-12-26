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

/// Appends `value` in lowercase hexadecimal without the `write!` formatting machinery.
pub(crate) fn push_hex(out: &mut String, mut value: u32) {
	const HEX: &[u8; 16] = b"0123456789abcdef";
	let mut buffer = [0u8; 8];
	let mut at = buffer.len();
	loop {
		at -= 1;
		buffer[at] = HEX[(value & 0xf) as usize];
		value >>= 4;
		if value == 0 {
			break;
		}
	}
	// SAFETY: `buffer[at..]` consists only of lowercase ASCII hexadecimal digits.
	out.push_str(unsafe { std::str::from_utf8_unchecked(&buffer[at..]) });
}

/// Appends `value` in decimal without the `write!` formatting machinery.
pub(crate) fn push_u32(out: &mut String, value: u32) {
	let mut buffer = [0u8; 10];
	let mut at = buffer.len();
	let mut value = value;
	loop {
		at -= 1;
		buffer[at] = b'0' + (value % 10) as u8;
		value /= 10;
		if value == 0 {
			break;
		}
	}
	// SAFETY: `buffer[at..]` consists only of ASCII digits written by the loop above.
	out.push_str(unsafe { std::str::from_utf8_unchecked(&buffer[at..]) });
}
