//! The successors of large macrostates over one symbol at a time, through a row of bits per symbol (libmata's
//! `internal::MacrostateSymbolPosts`).
//!
//! [`SyncIter`](crate::sync_iter::SyncIter) steps every state of a macrostate past every symbol below the one asked
//! for. Here the states of a macrostate with a post over a symbol are the and of the symbol's row with the
//! macrostate, and only their posts are read. The union is the same sorted set.

use crate::sync_iter::unite_targets;
use crate::{Nfa, SmallStateSet, State, Symbol};

/// Smaller macrostates keep the synchronized iterator.
pub(super) const MIN_MACROSTATE: usize = 32;
/// At most 8 MiB of rows.
const MAX_WORDS: usize = 1 << 20;

pub(super) struct MacrostateSymbolPosts<'a> {
	aut: &'a Nfa,
	num_words: usize,
	symbols: Vec<Symbol>,
	rows: Vec<u64>,
	macrostate: Vec<u64>,
	first_word: usize,
	end_word: usize,
	targets: Vec<&'a SmallStateSet>,
	union_words: Vec<u64>,
	union_buffer: Vec<State>,
}

impl<'a> MacrostateSymbolPosts<'a> {
	pub(super) fn new(aut: &'a Nfa) -> Self {
		let num_words = aut.num_states().div_ceil(64);
		let posts = aut.delta.posts();
		let mut symbols: Vec<Symbol> = posts
			.iter()
			.flat_map(|post| post.iter().map(|symbol_post| symbol_post.symbol))
			.collect();
		symbols.sort_unstable();
		symbols.dedup();
		let mut rows = Vec::new();
		if symbols.len() * num_words > MAX_WORDS {
			symbols.clear();
		} else {
			rows = vec![0; symbols.len() * num_words];
			for (state, post) in posts.iter().enumerate() {
				// Both are sorted: walk the symbols forward instead of searching each one.
				let mut at = 0;
				for symbol_post in post.iter() {
					at += symbols[at..].partition_point(|&symbol| symbol < symbol_post.symbol);
					rows[at * num_words + state / 64] |= 1 << (state % 64);
				}
			}
		}
		MacrostateSymbolPosts {
			aut,
			num_words,
			symbols,
			rows,
			macrostate: vec![0; num_words],
			first_word: 0,
			end_word: 0,
			targets: Vec::new(),
			union_words: Vec::new(),
			union_buffer: Vec::new(),
		}
	}

	/// Whether `macrostate` is better served here than by a synchronized iterator.
	pub(super) fn serves(&self, macrostate: &[State]) -> bool {
		!self.rows.is_empty() && macrostate.len() >= MIN_MACROSTATE
	}

	/// Makes the sorted `macrostate`, which [`Self::serves`], the one [`Self::post`] reads.
	pub(super) fn load(&mut self, macrostate: &[State]) {
		self.macrostate[self.first_word..self.end_word].fill(0);
		let (Some(&first), Some(&last)) = (macrostate.first(), macrostate.last()) else {
			self.end_word = self.first_word;
			return;
		};
		self.first_word = first as usize / 64;
		self.end_word = last as usize / 64 + 1;
		for &state in macrostate {
			self.macrostate[state as usize / 64] |= 1 << (state % 64);
		}
	}

	/// The sorted successors of the loaded macrostate over `symbol`.
	pub(super) fn post(&mut self, symbol: Symbol) -> Vec<State> {
		let Ok(index) = self.symbols.binary_search(&symbol) else {
			return Vec::new();
		};
		let row = &self.rows[index * self.num_words..(index + 1) * self.num_words];
		let delta = &self.aut.delta;
		self.targets.clear();
		let span = self.first_word..self.end_word;
		for (word, (&row_word, &macrostate_word)) in span
			.clone()
			.zip(row[span.clone()].iter().zip(&self.macrostate[span]))
		{
			let mut states = row_word & macrostate_word;
			while states != 0 {
				let state = (word * 64) as State + states.trailing_zeros();
				let symbol_post = delta
					.state_post(state)
					.find(symbol)
					.expect("the row marks a post over the symbol");
				self.targets.push(&symbol_post.targets);
				states &= states - 1;
			}
		}
		unite_targets(
			self.targets.iter().map(|targets| targets.as_slice()),
			&mut self.union_words,
			&mut self.union_buffer,
		)
	}
}

#[cfg(test)]
mod tests {
	use super::{MIN_MACROSTATE, MacrostateSymbolPosts};
	use crate::ops::inclusion::is_included;
	use crate::sync_iter::SyncIter;
	use crate::{Nfa, State};

	/// A deterministic pseudo-random generator (`SplitMix64`).
	struct Rng(u64);

	impl Rng {
		fn draw(&mut self, bound: u64) -> u64 {
			self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
			let mut z = self.0;
			z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
			z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
			(z ^ (z >> 31)) % bound
		}
	}

	/// A random automaton over symbols `0..symbols` spanning several bitmap words.
	fn random_nfa(rng: &mut Rng, num_states: State, symbols: u64, edges: u64) -> Nfa {
		let mut aut = Nfa::with_states(num_states as usize);
		aut.initial.insert(0);
		for state in 0..num_states {
			if rng.draw(5) == 0 {
				aut.final_.insert(state);
			}
			for _ in 0..rng.draw(edges) {
				let symbol = rng.draw(symbols) as State;
				aut.add_transition(state, symbol, rng.draw(u64::from(num_states)) as State);
			}
		}
		aut
	}

	#[test]
	fn rows_find_the_posts_the_synchronized_iterator_finds() {
		let mut rng = Rng(7);
		let aut = random_nfa(&mut rng, 200, 6, 5);
		let mut rows = MacrostateSymbolPosts::new(&aut);
		let mut sync_iter = SyncIter::new();
		for _ in 0..50 {
			let macrostate: Vec<State> = (0..200).filter(|_| rng.draw(3) == 0).collect();
			assert!(macrostate.len() >= MIN_MACROSTATE && rows.serves(&macrostate));
			rows.load(&macrostate);
			sync_iter.reset();
			for &state in &macrostate {
				sync_iter.push(aut.delta.state_post(state));
			}
			// Includes a symbol no state reads.
			for symbol in 0..7 {
				let expected = if sync_iter.synchronize_with(symbol) {
					sync_iter.unify_targets()
				} else {
					Vec::new()
				};
				assert_eq!(rows.post(symbol), expected, "symbol {symbol}");
			}
		}
	}

	#[test]
	fn inclusion_through_rows_finds_included_and_separated_automata() {
		const NEW_SYMBOL: State = 3;
		// Each seed switches to rows on the included automaton; seed 3 also on the separated one.
		for seed in [0, 1, 3] {
			let mut rng = Rng(seed);
			// Every state of the bigger automaton is initial and reaches a final sink reading every old symbol, so
			// its macrostates stay large and it accepts every word over the old symbols.
			let mut bigger = random_nfa(&mut rng, 80, 3, 10);
			let sink = 79;
			bigger.final_.insert(sink);
			for state in 0..80 {
				bigger.initial.insert(state);
				for symbol in 0..3 {
					bigger.add_transition(state, symbol, sink);
				}
			}
			// A smaller automaton over the old symbols is included; edges over a symbol the bigger one never reads
			// separate them exactly when an accepting run takes one.
			let smaller = random_nfa(&mut rng, 40, 3, 6);
			let mut mutated = smaller.clone();
			let mut new_edges = Vec::new();
			for _ in 0..2 {
				let edge = (rng.draw(40) as State, rng.draw(40) as State);
				mutated.add_transition(edge.0, NEW_SYMBOL, edge.1);
				new_edges.push(edge);
			}
			let useful = mutated.get_useful_states();
			let separated = new_edges
				.iter()
				.any(|&(source, target)| useful[source as usize] && useful[target as usize]);
			assert!(is_included(&smaller, &bigger), "seed {seed}");
			assert_eq!(is_included(&mutated, &bigger), !separated, "seed {seed}");
		}
	}
}
