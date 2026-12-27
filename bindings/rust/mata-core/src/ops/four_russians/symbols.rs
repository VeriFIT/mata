//! Symbol classes: the symbols of a relation, grouped into classes of symbols with the same transitions.

use super::{ClassId, NO_ID, SetBits, SymbolIndex, WORD_BITS};
use crate::hash::hash_range;
use crate::{Delta, State, StatePost, Symbol};

/// Sorted symbols of `delta`.
fn used_symbols(delta: &Delta) -> Vec<Symbol> {
	let mut num_of_symbol_posts = 0;
	let mut max_symbol: Symbol = 0;
	// Count the symbol posts and find the largest symbol.
	for state_post in delta.posts() {
		let Some(last) = state_post.last() else {
			continue;
		};
		num_of_symbol_posts += state_post.len();
		max_symbol = max_symbol.max(last.symbol); // Symbol posts are sorted.
	}

	let mut symbols = Vec::new();
	let num_of_words = (max_symbol / WORD_BITS) as usize + 1;
	// Collected in a bit vector when that is cheaper than sorting.
	if num_of_words <= num_of_symbol_posts {
		// Mark the used symbols in a bit vector, then read them out in order.
		let mut used = vec![0u64; num_of_words];
		for state_post in delta.posts() {
			for symbol_post in state_post.iter() {
				used[(symbol_post.symbol / WORD_BITS) as usize] |=
					1u64 << (symbol_post.symbol % WORD_BITS);
			}
		}
		for (word, &bits) in used.iter().enumerate() {
			for bit in SetBits(bits) {
				symbols.push((word as u32) * WORD_BITS + bit);
			}
		}
	} else {
		// Collect all symbols, then sort them and remove the duplicates.
		symbols.reserve(num_of_symbol_posts);
		for state_post in delta.posts() {
			symbols.extend(state_post.iter().map(|symbol_post| symbol_post.symbol));
		}
		symbols.sort_unstable();
		symbols.dedup();
	}
	symbols
}

/// First position in `from..symbols.len()` not less than `symbol`: doubling steps from `from`, then binary
/// search.
#[inline]
fn lower_bound_from(symbols: &[Symbol], from: usize, symbol: Symbol) -> usize {
	let size = symbols.len() - from;
	if size == 0 || symbols[from] >= symbol {
		return from;
	}
	// Invariant: symbols[from + bound / 2] < symbol.
	let mut bound = 1;
	while bound < size && symbols[from + bound] < symbol {
		bound *= 2;
	}
	let low = from + bound / 2 + 1;
	let high = from + (bound + 1).min(size);
	low + symbols[low..high].partition_point(|&other| other < symbol)
}

/// Calls `f(index, targets)` for every symbol post of `state_post` with targets; `index` is the position of
/// the symbol in `symbols`.
#[inline]
pub(super) fn for_each_symbol_post<'a>(
	state_post: &'a StatePost,
	symbols: &[Symbol],
	mut f: impl FnMut(SymbolIndex, &'a [State]),
) {
	let mut symbol_at = 0;
	for symbol_post in state_post.iter() {
		if symbol_post.targets.is_empty() {
			continue;
		}
		// The symbols increase, so search on from the previous one.
		symbol_at = lower_bound_from(symbols, symbol_at, symbol_post.symbol);
		f(symbol_at as SymbolIndex, symbol_post.targets.as_slice());
		symbol_at += 1;
	}
}

/// Partition of the symbols into classes, which can only be split.
struct Partition {
	class_of: Vec<ClassId>,
	class_size: Vec<usize>,
	/// The number of non-empty classes.
	num_of_classes: usize,
}

impl Partition {
	/// All symbols in one class.
	fn new(num_of_symbols: usize) -> Self {
		Partition {
			class_of: vec![0; num_of_symbols],
			class_size: vec![num_of_symbols],
			num_of_classes: 1,
		}
	}

	fn all_singletons(&self) -> bool {
		self.num_of_classes == self.class_of.len()
	}

	fn new_class(&mut self) -> ClassId {
		self.class_size.push(0);
		super::to_id(self.class_size.len() - 1)
	}

	fn move_to(&mut self, symbol: SymbolIndex, to: ClassId) {
		let from = &mut self.class_size[self.class_of[symbol as usize] as usize];
		*from -= 1;
		if *from == 0 {
			self.num_of_classes -= 1;
		}
		let to_size = &mut self.class_size[to as usize];
		if *to_size == 0 {
			self.num_of_classes += 1;
		}
		*to_size += 1;
		self.class_of[symbol as usize] = to;
	}
}

/// A symbol with targets in the state being processed.
struct Occurrence<'a> {
	class_id: ClassId,
	/// Hash of the targets, computed only when needed.
	hash: u64,
	symbol: SymbolIndex,
	targets: &'a [State],
}

/// Partition refinement: symbols `a` and `b` share a class iff `delta(q, a) = delta(q, b)` for every state
/// `q`.
fn refine_classes(delta: &Delta, symbols: &[Symbol]) -> Vec<ClassId> {
	let mut partition = Partition::new(symbols.len());
	let mut occurrences: Vec<Occurrence<'_>> = Vec::new();
	// Split the classes by the targets in each state in turn.
	for state_post in delta.posts() {
		// Classes can only split, so stop once all are single symbols.
		if partition.all_singletons() {
			break;
		}

		occurrences.clear();
		for_each_symbol_post(state_post, symbols, |symbol, targets| {
			let class_id = partition.class_of[symbol as usize];
			if partition.class_size[class_id as usize] > 1 {
				occurrences.push(Occurrence {
					class_id,
					hash: 0,
					symbol,
					targets,
				});
			}
		});
		occurrences.sort_unstable_by_key(|occurrence| occurrence.class_id);
		// Split the class of each run of symbols by their targets in this state.
		for run in occurrences.chunk_by_mut(|lhs, rhs| lhs.class_id == rhs.class_id) {
			if run.len() == 1 {
				// Separate it from the rest of its class.
				let class_id = partition.new_class();
				partition.move_to(run[0].symbol, class_id);
				continue;
			}

			// Nothing to split: the whole class has the same targets (the common case, so checked before
			// hashing).
			if run.len() == partition.class_size[run[0].class_id as usize]
				&& run[1..]
					.iter()
					.all(|occurrence| occurrence.targets == run[0].targets)
			{
				continue;
			}

			for occurrence in run.iter_mut() {
				occurrence.hash = hash_range(occurrence.targets);
			}
			// Symbols with the same targets become adjacent.
			run.sort_unstable_by_key(|occurrence| occurrence.hash);

			// Each symbol joins an earlier symbol with the same targets, or starts a new class.
			for index in 0..run.len() {
				let mut to = NO_ID;
				for earlier in (0..index).rev() {
					if run[earlier].hash != run[index].hash {
						break;
					}
					if run[earlier].targets == run[index].targets {
						to = partition.class_of[run[earlier].symbol as usize];
						break;
					}
				}
				if to == NO_ID {
					to = partition.new_class();
				}
				partition.move_to(run[index].symbol, to);
			}
		}
	}
	partition.class_of
}

/// Symbols of a transition relation, grouped into classes of symbols with the same transitions in every
/// state. Like mintermization, but for explicit alphabets. Classes are numbered by their smallest symbol.
pub(super) struct SymbolClasses {
	symbols: Vec<Symbol>,
	class_of: Vec<ClassId>,
	members: Vec<Vec<SymbolIndex>>,
	all_singletons: bool,
}

impl SymbolClasses {
	/// Classes of the symbols of `delta`, or one class per symbol when `group` is false.
	pub(super) fn new(delta: &Delta, group: bool) -> Self {
		let symbols = used_symbols(delta);
		let classes = if group && symbols.len() > 1 {
			refine_classes(delta, &symbols)
		} else {
			(0..symbols.len() as ClassId).collect()
		};

		// Renumber the classes by their smallest symbol.
		let num_of_ids = classes.iter().max().map_or(0, |&max| max as usize + 1);
		let mut renumbered = vec![NO_ID; num_of_ids];
		let mut class_of = vec![0; symbols.len()];
		let mut members: Vec<Vec<SymbolIndex>> = Vec::new();
		for (index, &class) in classes.iter().enumerate() {
			let class_id = &mut renumbered[class as usize];
			if *class_id == NO_ID {
				*class_id = members.len() as ClassId;
				members.push(Vec::new());
			}
			class_of[index] = *class_id;
			members[*class_id as usize].push(index as SymbolIndex);
		}
		let all_singletons = members.len() == symbols.len();
		SymbolClasses {
			symbols,
			class_of,
			members,
			all_singletons,
		}
	}

	pub(super) fn symbols(&self) -> &[Symbol] {
		&self.symbols
	}

	pub(super) fn num_of_symbols(&self) -> usize {
		self.symbols.len()
	}

	pub(super) fn num_of_classes(&self) -> usize {
		self.members.len()
	}

	pub(super) fn all_singletons(&self) -> bool {
		self.all_singletons
	}

	pub(super) fn symbol(&self, index: SymbolIndex) -> Symbol {
		self.symbols[index as usize]
	}

	pub(super) fn class_of(&self, index: SymbolIndex) -> ClassId {
		self.class_of[index as usize]
	}

	/// Symbols of the class `class_id`, in increasing order.
	pub(super) fn members(&self, class_id: ClassId) -> &[SymbolIndex] {
		&self.members[class_id as usize]
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Nfa;

	#[test]
	fn classes_group_symbols_with_equal_transitions() {
		let mut aut = Nfa::new();
		// Symbols 1 and 7 agree everywhere, 3 differs in state 1, 9 only has an empty post.
		for (source, symbol, target) in [
			(0, 1, 1),
			(0, 7, 1),
			(0, 3, 1),
			(1, 1, 0),
			(1, 7, 0),
			(1, 3, 1),
		] {
			aut.add_transition(source, symbol, target);
		}
		aut.delta.mutable_state_post(1).find_or_insert(9);
		let classes = SymbolClasses::new(&aut.delta, true);
		assert_eq!(classes.symbols(), &[1, 3, 7, 9]);
		assert_eq!(classes.num_of_classes(), 3);
		assert_eq!(classes.members(0), &[0, 2]);
		assert_eq!(classes.members(1), &[1]);
		assert_eq!(classes.members(2), &[3]);
		assert!(!classes.all_singletons());
	}

	#[test]
	fn lower_bound_from_gallops() {
		let symbols: Vec<Symbol> = (0..100).map(|s| 2 * s).collect();
		for from in [0, 3, 50] {
			for symbol in 0..210 {
				let expected = from + symbols[from..].partition_point(|&s| s < symbol);
				assert_eq!(lower_bound_from(&symbols, from, symbol), expected);
			}
		}
	}
}
