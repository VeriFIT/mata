//! The processed antichain of the antichain checks: libmata's `internal::ProcessedAntichain`
//! (`src/nfa/antichain-inclusion.hh`) and `algorithms::macrostate_signature`.

use crate::State;

/// The OR of `1 << (q % 64)` over the states `q` of `macrostate`: a bit of `a` missing from `b` proves
/// `a ⊄ b`.
#[inline]
pub(crate) fn macrostate_signature(macrostate: &[State]) -> u64 {
	macrostate
		.iter()
		.fold(0, |signature, &state| signature | (1u64 << (state & 63)))
}

/// Whether the sorted set `smaller` is a subset of the sorted set `bigger` (`std::includes`).
#[inline]
pub(super) fn is_subset(smaller: &[State], bigger: &[State]) -> bool {
	let mut at = 0;
	for &state in smaller {
		loop {
			let Some(&candidate) = bigger.get(at) else {
				return false;
			};
			if state < candidate {
				return false;
			}
			at += 1;
			if candidate == state {
				break;
			}
		}
	}
	true
}

/// A search node the antichain stores: read through its macrostate only.
pub(crate) trait Macrostate {
	/// The macrostate of the bigger automaton, sorted.
	fn bigger_set(&self) -> &[State];
}

#[derive(Clone, Copy, Debug)]
struct Entry {
	signature: u64,
	node: usize,
}

#[derive(Clone, Debug)]
struct Bucket {
	cardinality: usize,
	entries: Vec<Entry>,
}

/// The macrostates processed for one state of the smaller automaton, bucketed by cardinality: only occupied
/// cardinalities, increasing, none empty.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProcessedAntichain {
	buckets: Vec<Bucket>,
}

impl ProcessedAntichain {
	/// Whether this exact macrostate was stored.
	pub(crate) fn contains_exact<N: Macrostate>(
		&self,
		nodes: &[N],
		succ_set: &[State],
		succ_signature: u64,
	) -> bool {
		let at = self
			.buckets
			.partition_point(|bucket| bucket.cardinality < succ_set.len());
		at < self.buckets.len()
			&& self.buckets[at].entries.iter().any(|stored| {
				stored.signature == succ_signature && nodes[stored.node].bigger_set() == succ_set
			})
	}

	/// Whether some stored macrostate is a subset of `succ_set`, and therefore dominates it.
	pub(crate) fn subsumes<N: Macrostate>(
		&self,
		nodes: &[N],
		succ_set: &[State],
		succ_signature: u64,
	) -> bool {
		let cardinality = succ_set.len();
		for bucket in &self.buckets {
			if bucket.cardinality > cardinality {
				break;
			}
			if bucket.cardinality == cardinality {
				// A subset of the same cardinality is the set itself.
				return bucket.entries.iter().any(|anti| {
					anti.signature == succ_signature && nodes[anti.node].bigger_set() == succ_set
				});
			}
			for anti in &bucket.entries {
				if anti.signature & !succ_signature != 0 {
					continue;
				}
				if is_subset(nodes[anti.node].bigger_set(), succ_set) {
					return true;
				}
			}
		}
		false
	}

	/// Removes every stored strict superset of `succ_set` and passes its node to `on_pruned`.
	pub(crate) fn prune<N: Macrostate>(
		&mut self,
		nodes: &mut [N],
		succ_set: &[State],
		succ_signature: u64,
		mut on_pruned: impl FnMut(&mut N),
	) {
		let mut at = self
			.buckets
			.partition_point(|bucket| bucket.cardinality <= succ_set.len());
		while at < self.buckets.len() {
			let bucket = &mut self.buckets[at];
			bucket.entries.retain(|stored| {
				if succ_signature & !stored.signature != 0 {
					return true;
				}
				let node = &mut nodes[stored.node];
				if !is_subset(succ_set, node.bigger_set()) {
					return true;
				}
				on_pruned(node);
				false
			});
			if bucket.entries.is_empty() {
				self.buckets.remove(at);
			} else {
				at += 1;
			}
		}
	}

	/// Stores the node `node_idx` with the signature `signature`.
	pub(crate) fn insert<N: Macrostate>(&mut self, nodes: &[N], node_idx: usize, signature: u64) {
		let cardinality = nodes[node_idx].bigger_set().len();
		let at = self
			.buckets
			.partition_point(|bucket| bucket.cardinality < cardinality);
		if at == self.buckets.len() || self.buckets[at].cardinality != cardinality {
			self.buckets.insert(
				at,
				Bucket {
					cardinality,
					entries: Vec::new(),
				},
			);
		}
		self.buckets[at].entries.push(Entry {
			signature,
			node: node_idx,
		});
	}
}

#[cfg(test)]
mod tests {
	use super::is_subset;

	#[test]
	fn subset_of_sorted_sets() {
		assert!(is_subset(&[], &[]));
		assert!(is_subset(&[], &[1]));
		assert!(is_subset(&[1, 4], &[0, 1, 3, 4]));
		assert!(!is_subset(&[1, 2], &[0, 1, 3, 4]));
		assert!(!is_subset(&[5], &[0, 1, 3, 4]));
		assert!(!is_subset(&[1], &[]));
	}
}
