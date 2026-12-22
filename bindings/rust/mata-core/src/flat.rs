//! A flat `u32` encoding of automata, which `mata-core-bench` exchanges with libmata.
//!
//! An automaton is `n`, the number of initial states and the initial states, the number of final states and
//! the final states, then for each state `0..n` its number of symbol posts and, per post, the symbol, the
//! number of targets, and the targets. A transducer is its automaton followed by the number of levels, the
//! length of its level vector, and the levels. A group (automata over one alphabet) is the number of automata,
//! then per automaton its length in words and its encoding.

use crate::nft::Levels;
use crate::{Delta, Nfa, Nft, SmallStateSet, SparseSet, StatePost, SymbolPost};

/// Malformed flat data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Truncated;

struct Reader<'a> {
	words: &'a [u32],
	at: usize,
}

impl<'a> Reader<'a> {
	fn next(&mut self) -> Result<u32, Truncated> {
		let word = *self.words.get(self.at).ok_or(Truncated)?;
		self.at += 1;
		Ok(word)
	}

	fn take(&mut self, len: u32) -> Result<&'a [u32], Truncated> {
		let end = self.at + len as usize;
		let slice = self.words.get(self.at..end).ok_or(Truncated)?;
		self.at = end;
		Ok(slice)
	}
}

/// Decodes one automaton. The initial and final states keep their order.
///
/// # Errors
///
/// [`Truncated`] if `words` ends early.
pub fn decode(words: &[u32]) -> Result<Nfa, Truncated> {
	let mut reader = Reader { words, at: 0 };
	read_nfa(&mut reader)
}

fn read_nfa(reader: &mut Reader<'_>) -> Result<Nfa, Truncated> {
	let n = reader.next()? as usize;
	let num_initial = reader.next()?;
	let initial: SparseSet = reader.take(num_initial)?.iter().copied().collect();
	let num_final = reader.next()?;
	let final_: SparseSet = reader.take(num_final)?.iter().copied().collect();
	let mut posts = Vec::with_capacity(n);
	for _ in 0..n {
		let num_posts = reader.next()?;
		let mut post = Vec::with_capacity(num_posts as usize);
		for _ in 0..num_posts {
			let symbol = reader.next()?;
			let num_targets = reader.next()?;
			post.push(SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(reader.take(num_targets)?),
			});
		}
		posts.push(StatePost(post));
	}
	Ok(Nfa {
		delta: Delta::from_posts(posts),
		initial,
		final_,
	})
}

/// Decodes one transducer. The initial and final states keep their order.
///
/// # Errors
///
/// [`Truncated`] if `words` ends early.
pub fn decode_nft(words: &[u32]) -> Result<Nft, Truncated> {
	let mut reader = Reader { words, at: 0 };
	let aut = read_nfa(&mut reader)?;
	let num_levels = reader.next()? as usize;
	let len = reader.next()?;
	let levels = reader.take(len)?.to_vec();
	Ok(Nft {
		aut,
		levels: Levels { levels, num_levels },
	})
}

/// Encodes `aut` with `n = aut.num_states()`; the initial and final states keep their order.
#[must_use]
pub fn encode(aut: &Nfa) -> Vec<u32> {
	let n = aut.num_states();
	let mut words = Vec::with_capacity(3 + n + aut.initial.len() + aut.final_.len());
	words.push(n as u32);
	words.push(aut.initial.len() as u32);
	words.extend(aut.initial.iter());
	words.push(aut.final_.len() as u32);
	words.extend(aut.final_.iter());
	for state in 0..n {
		let post = aut.delta.state_post(state as u32);
		words.push(post.len() as u32);
		for symbol_post in post.iter() {
			words.push(symbol_post.symbol);
			words.push(symbol_post.targets.len() as u32);
			words.extend_from_slice(&symbol_post.targets);
		}
	}
	words
}

/// Encodes `nft`: its automaton as [`encode`] does, then its levels.
#[must_use]
pub fn encode_nft(nft: &Nft) -> Vec<u32> {
	let mut words = encode(&nft.aut);
	words.push(nft.levels.num_levels as u32);
	words.push(nft.levels.len() as u32);
	words.extend_from_slice(&nft.levels.levels);
	words
}

/// Splits a group into the encodings of its automata.
///
/// # Errors
///
/// [`Truncated`] if `words` ends early.
pub fn split_group(words: &[u32]) -> Result<Vec<&[u32]>, Truncated> {
	let mut reader = Reader { words, at: 0 };
	let count = reader.next()?;
	(0..count)
		.map(|_| {
			let len = reader.next()?;
			reader.take(len)
		})
		.collect()
}

/// Reads a file of little-endian `u32` words.
///
/// # Errors
///
/// The error of reading the file.
pub fn read_words(path: &std::path::Path) -> std::io::Result<Vec<u32>> {
	let bytes = std::fs::read(path)?;
	let (words, _) = bytes.as_chunks::<4>();
	Ok(words.iter().map(|word| u32::from_le_bytes(*word)).collect())
}

/// Writes `words` as little-endian `u32` words.
///
/// # Errors
///
/// The error of writing the file.
pub fn write_words(path: &std::path::Path, words: &[u32]) -> std::io::Result<()> {
	let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
	std::fs::write(path, bytes)
}
