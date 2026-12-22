//! Alphabet partitioning for interval NFTs (libmata's `nftintv::AlphabetPartition`).

use crate::nfaintv::{Delta, Interval, NfaIntv};
use crate::nft::DEFAULT_LEVEL;
use crate::nftintv::NftIntv;
use crate::{DONT_CARE, EPSILON, Level, Nfa, Nft, State, StatePost, Symbol, SymbolPost, Word};

/// How labels of jumps are cut into classes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JumpClasses {
	/// Every ordinary symbol read by a jump is a class of its own.
	#[default]
	Singletons,
	/// Cut jumps like other labels, for algorithms that treat symbols as opaque and keep jumps whole.
	Labels,
}

/// The coarsest partition respecting the operand labels and requested alphabet.
#[derive(Clone, Debug)]
pub struct AlphabetPartition {
	starts: Vec<Symbol>,
}

impl AlphabetPartition {
	/// Builds the coarsest partition respecting all labels and the requested jump classes.
	#[must_use]
	pub fn new(automata: &[&NftIntv], intervals: &[Interval], jump_classes: JumpClasses) -> Self {
		let mut starts = Vec::new();
		for aut in automata {
			for post in aut.delta.posts() {
				for entry in post.entries() {
					cut(&mut starts, entry.interval);
				}
			}
			if jump_classes == JumpClasses::Singletons {
				cut_jumps(&mut starts, aut);
			}
		}
		for &interval in intervals {
			cut(&mut starts, interval);
		}
		starts.push(0);
		starts.push(DONT_CARE);
		starts.sort_unstable();
		starts.dedup();
		Self { starts }
	}

	/// Includes the labels of an interval NFA, for `apply`.
	#[must_use]
	pub fn with_nfa(aut: &NftIntv, nfa: &NfaIntv, intervals: &[Interval]) -> Self {
		let extra: Vec<_> = nfa
			.delta
			.posts()
			.iter()
			.flat_map(|post| post.entries().iter().map(|entry| entry.interval))
			.chain(intervals.iter().copied())
			.collect();
		Self::new(&[aut], &extra, JumpClasses::Singletons)
	}

	/// Number of ordinary classes.
	#[must_use]
	pub fn size(&self) -> usize {
		self.starts.len() - 1
	}

	/// Class containing `symbol`; special symbols are their own classes.
	#[must_use]
	pub fn number(&self, symbol: Symbol) -> Symbol {
		if symbol >= DONT_CARE {
			return symbol;
		}
		(self.starts.partition_point(|&start| start <= symbol) - 1) as Symbol
	}

	/// Interval represented by a class number.
	///
	/// # Panics
	/// When `number` does not name an ordinary class.
	#[must_use]
	pub fn interval(&self, number: Symbol) -> Interval {
		if number >= DONT_CARE {
			return Interval::singleton(number);
		}
		let index = number as usize;
		assert!(index + 1 < self.starts.len(), "no class with this number");
		Interval::new(self.starts[index], self.starts[index + 1] - 1)
	}

	/// Lowest symbol of a class.
	#[must_use]
	pub fn representative(&self, number: Symbol) -> Symbol {
		self.interval(number).lo
	}

	fn for_each_number(&self, interval: Interval, mut on_number: impl FnMut(Symbol)) {
		assert!(interval.lo <= interval.hi, "an interval with lo > hi");
		if interval.lo < DONT_CARE {
			let last = self.number(interval.hi.min(DONT_CARE - 1));
			for number in self.number(interval.lo)..=last {
				on_number(number);
			}
		}
		if interval.contains(DONT_CARE) {
			on_number(DONT_CARE);
		}
		if interval.contains(EPSILON) {
			on_number(EPSILON);
		}
	}

	/// Replaces interval labels by class numbers without changing states or levels.
	#[must_use]
	pub fn to_nft(&self, aut: &NftIntv) -> Nft {
		let mut delta = crate::Delta::with_states(aut.num_states());
		for (source, post) in aut.delta.posts().iter().enumerate() {
			let result = delta.mutable_state_post(source as State);
			for entry in post.entries() {
				self.for_each_number(entry.interval, |number| {
					result.push(SymbolPost {
						symbol: number,
						targets: entry.targets.clone(),
					});
				});
			}
		}
		Nft {
			aut: Nfa {
				delta,
				initial: aut.initial.clone(),
				final_: aut.final_.clone(),
			},
			levels: aut.levels.clone(),
		}
	}

	/// Replaces class numbers by their intervals and merges touching equal-target labels.
	#[must_use]
	pub fn from_nft(&self, nft: &Nft) -> NftIntv {
		let mut delta = Delta::with_states(nft.num_states());
		for (source, post) in nft.aut.delta.posts().iter().enumerate() {
			let result = delta.mutable_post(source as State);
			for entry in post.iter() {
				result.append(self.interval(entry.symbol), entry.targets.clone());
			}
		}
		NftIntv {
			delta,
			initial: nft.aut.initial.clone(),
			final_: nft.aut.final_.clone(),
			levels: if nft.levels.is_empty() {
				crate::Levels::filled(nft.levels.num_levels, nft.num_states(), 0)
			} else {
				nft.levels.clone()
			},
		}
	}

	/// Numbers an interval NFA with this partition.
	#[must_use]
	pub fn to_nfa(&self, aut: &NfaIntv) -> Nfa {
		let mut delta = crate::Delta::with_states(aut.num_states());
		for (source, post) in aut.delta.posts().iter().enumerate() {
			let result = delta.mutable_state_post(source as State);
			for entry in post.entries() {
				self.for_each_number(entry.interval, |number| {
					result.push(SymbolPost {
						symbol: number,
						targets: entry.targets.clone(),
					});
				});
			}
		}
		Nfa {
			delta,
			initial: aut.initial.clone(),
			final_: aut.final_.clone(),
		}
	}

	/// Expands class numbers in an explicit NFA back to every concrete symbol of each class.
	///
	/// This intentionally widens intervals symbol by symbol.
	#[must_use]
	pub fn expand_nfa(&self, aut: &Nfa) -> Nfa {
		let mut delta = crate::Delta::with_states(aut.num_states());
		for (source, post) in aut.delta.posts().iter().enumerate() {
			let result = delta.mutable_state_post(source as State);
			for entry in post.iter() {
				let interval = self.interval(entry.symbol);
				for symbol in interval.lo..=interval.hi {
					result.push(SymbolPost {
						symbol,
						targets: entry.targets.clone(),
					});
				}
			}
		}
		Nfa {
			delta,
			initial: aut.initial.clone(),
			final_: aut.final_.clone(),
		}
	}

	/// Sorted unique class numbers of concrete `symbols`.
	#[must_use]
	pub fn to_number_symbols(&self, symbols: &[Symbol]) -> Vec<Symbol> {
		let mut result: Vec<_> = symbols.iter().map(|&symbol| self.number(symbol)).collect();
		result.sort_unstable();
		result.dedup();
		result
	}

	/// Sorted unique class numbers covering `intervals`.
	#[must_use]
	pub fn to_numbers(&self, intervals: &[Interval]) -> Vec<Symbol> {
		let mut result = Vec::new();
		for &interval in intervals {
			self.for_each_number(interval, |number| result.push(number));
		}
		result.sort_unstable();
		result.dedup();
		result
	}

	/// Replaces every concrete input symbol by its class number.
	#[must_use]
	pub fn to_number_word(&self, word: &[Symbol]) -> Word {
		word.iter().map(|&symbol| self.number(symbol)).collect()
	}

	/// Replaces class numbers by their lowest concrete symbols.
	#[must_use]
	pub fn to_word(&self, word: &[Symbol]) -> Word {
		word.iter()
			.map(|&number| self.representative(number))
			.collect()
	}

	/// Replaces class numbers by their elementary intervals.
	#[must_use]
	pub fn to_interval_word(&self, word: &[Symbol]) -> Vec<Interval> {
		word.iter().map(|&number| self.interval(number)).collect()
	}
}

fn cut(starts: &mut Vec<Symbol>, interval: Interval) {
	assert!(interval.lo <= interval.hi, "an interval with lo > hi");
	if interval.lo >= DONT_CARE {
		return;
	}
	starts.push(interval.lo);
	starts.push(interval.hi.min(DONT_CARE - 1) + 1);
}

fn cut_jumps(starts: &mut Vec<Symbol>, aut: &NftIntv) {
	let num_levels = aut.levels.num_levels as Level;
	// A state beyond the recorded levels reads as the default level, like C++ `level_of`.
	let level_of = |state: usize| -> Level {
		if state < aut.levels.levels.len() {
			aut.levels.levels[state]
		} else {
			DEFAULT_LEVEL
		}
	};
	for (source, post) in aut.delta.posts().iter().enumerate() {
		let source_level = level_of(source);
		for entry in post.entries() {
			// The length as `mata::nft` measures it: a target level below the source level wraps around.
			let is_jump = entry.targets.iter().any(|&target| {
				let target_level = level_of(target as usize);
				let length = if target_level == 0 {
					num_levels - source_level
				} else {
					target_level - source_level
				};
				length != 1
			});
			if !is_jump || entry.interval.lo >= DONT_CARE {
				continue;
			}
			let last = entry.interval.hi.min(DONT_CARE - 1);
			for symbol in entry.interval.lo..=last {
				starts.push(symbol);
			}
			starts.push(last + 1);
		}
	}
}

/// Converts an explicit post back to interval entries without consulting a partition.
pub(crate) fn post_from_symbols(post: &StatePost) -> crate::nfaintv::IntervalPost {
	let mut result = crate::nfaintv::IntervalPost::default();
	for entry in post.iter() {
		result.append(Interval::singleton(entry.symbol), entry.targets.clone());
	}
	result
}
