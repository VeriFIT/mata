//! Symbols with the same transitions.
//!
//! All symbols start in one class. For each state in turn, a class is split into the symbols with the same targets.

use std::cmp::Ordering;
use std::hash::BuildHasher;
use std::iter;

use mata_types::collections::slices::Buckets;
use mata_types::number;
use rustc_hash::FxBuildHasher;

use crate::delta::{Post, near_partition_point, skip_below};
use crate::{Delta, State, Symbol};

number! {
    /// A class of symbols, numbered in the order of the least symbols of the classes.
    pub(super) ClassId
}

/// The symbols of all transitions in classes. The symbols of a class have the same targets in every state, so it is
/// enough to follow one of them.
#[derive(Clone, Debug)]
pub(super) struct SymbolClasses {
    /// The symbols of all transitions, sorted.
    symbols: Vec<Symbol>,
    /// The class of each symbol, in the order of `symbols`.
    class_of: Vec<ClassId>,
    /// The least symbol of each class, which are in increasing order.
    representatives: Vec<Symbol>,
    members: Buckets<Symbol>,
}

impl SymbolClasses {
    /// The largest classes of the symbols of `delta`, or of those that are also in the sorted slice `kept`.
    pub(super) fn new(delta: &Delta, kept: Option<&[Symbol]>) -> SymbolClasses {
        let symbols = used_symbols(delta, kept);
        let parts = refine(delta, &symbols);

        SymbolClasses::numbered(symbols, &parts)
    }

    /// The symbols of `delta`, or those that are also in `kept`, each in a class of its own.
    pub(super) fn singletons(delta: &Delta, kept: Option<&[Symbol]>) -> SymbolClasses {
        let symbols = used_symbols(delta, kept);
        let parts = (0..symbols.len()).collect::<Vec<_>>();

        SymbolClasses::numbered(symbols, &parts)
    }

    /// The classes of the symbols with the given part for each symbol.
    fn numbered(symbols: Vec<Symbol>, parts: &[usize]) -> SymbolClasses {
        let num_parts = parts.iter().max().map_or(0, |&part| part + 1);
        let mut class_of_part = vec![None; num_parts];
        let mut representatives = Vec::new();
        let class_of = parts
            .iter()
            .zip(&symbols)
            .map(|(&part, &symbol)| {
                *class_of_part[part].get_or_insert_with(|| {
                    representatives.push(symbol);
                    ClassId::from(representatives.len() - 1)
                })
            })
            .collect::<Vec<ClassId>>();

        let members = class_of
            .iter()
            .map(|class| class.index())
            .zip(symbols.iter().copied());

        let members = Buckets::from_items(representatives.len(), members);

        SymbolClasses {
            symbols,
            class_of,
            representatives,
            members,
        }
    }

    /// The number of classes.
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.representatives.len()
    }

    #[inline]
    pub(super) fn num_symbols(&self) -> usize {
        self.symbols.len()
    }

    /// Whether every symbol has a class of its own.
    #[inline]
    pub(super) fn are_singletons(&self) -> bool {
        self.len() == self.num_symbols()
    }

    /// The symbols with their classes, in increasing order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (Symbol, ClassId)> {
        self.symbols
            .iter()
            .copied()
            .zip(self.class_of.iter().copied())
    }

    /// The least symbol of a class.
    #[inline]
    pub(super) fn representative(&self, class: ClassId) -> Symbol {
        self.representatives[class]
    }

    /// The symbols of a class, in increasing order.
    #[inline]
    pub(super) fn members(&self, class: ClassId) -> &[Symbol] {
        self.members.get(class.index())
    }

    /// The targets of the state with the given post under every class that has some, in the order of the classes.
    pub(super) fn targets<'a>(
        &'a self,
        post: &'a Post,
    ) -> impl Iterator<Item = (ClassId, &'a [State])> {
        find_symbols(&self.representatives, post)
            .map(|(index, targets)| (ClassId::from(index), targets))
    }
}

/// The position in the sorted slice `symbols` and the targets of every entry whose symbol is there.
fn find_symbols<'a>(
    symbols: &'a [Symbol],
    post: &'a Post,
) -> impl Iterator<Item = (usize, &'a [State])> {
    let mut position = 0;
    let mut entries = &post[..];

    iter::from_fn(move || {
        loop {
            let &symbol = symbols.get(position)?;
            let (entry, rest) = entries.split_first()?;

            // If one side has much less symbols, it skips over most of the other one.
            match entry.key().cmp(&symbol) {
                Ordering::Less => entries = skip_below(rest, symbol),
                Ordering::Greater => position = first_not_below(symbols, position + 1, entry.key()),
                Ordering::Equal => {
                    let found = position;
                    position += 1;
                    entries = rest;

                    if !entry.targets().is_empty() {
                        return Some((found, entry.targets()));
                    }
                }
            }
        }
    })
}

/// The position of the first symbol from `start` on that is not below `symbol`.
fn first_not_below(symbols: &[Symbol], start: usize, symbol: Symbol) -> usize {
    start + near_partition_point(&symbols[start..], |&other| other < symbol)
}

/// The symbols of the transitions, sorted, without those that are not in `kept`.
fn used_symbols(delta: &Delta, kept: Option<&[Symbol]>) -> Vec<Symbol> {
    let mut symbols = delta.used_keys().to_vec();

    if let Some(kept) = kept {
        symbols.retain(|symbol| kept.binary_search(symbol).is_ok());
    }

    symbols
}

/// A symbol with transitions from the state that splits the parts.
#[derive(Clone, Copy, Debug)]
struct Occurrence<'a> {
    part: usize,
    /// The hash of the targets, or zero if it is not needed.
    hash: u64,
    targets: &'a [State],
    /// The position of the symbol.
    symbol: usize,
}

/// A partition of the symbols, which only gets finer.
#[derive(Clone, Debug)]
struct SymbolPartition {
    part_of: Vec<usize>,
    /// The number of symbols in each part. Emptied parts stay.
    sizes: Vec<usize>,
    num_nonempty: usize,
}

impl SymbolPartition {
    /// All symbols in one part.
    fn new(num_symbols: usize) -> SymbolPartition {
        SymbolPartition {
            part_of: vec![0; num_symbols],
            sizes: vec![num_symbols],
            num_nonempty: 1,
        }
    }

    fn has_only_singletons(&self) -> bool {
        self.num_nonempty >= self.part_of.len()
    }

    /// Splits the part of the symbols in `run`, which are all of its symbols with transitions from some state.
    fn split(&mut self, run: &mut [Occurrence<'_>]) {
        let is_whole_part = run.len() == self.sizes[run[0].part];

        // In most states the symbols of a part agree, and the comparison is cheaper than the hashes.
        if is_whole_part && run.iter().all(|other| other.targets == run[0].targets) {
            return;
        }

        if run.len() > 1 {
            for occurrence in run.iter_mut() {
                occurrence.hash = FxBuildHasher.hash_one(occurrence.targets);
            }

            run.sort_unstable_by_key(|occurrence| (occurrence.hash, occurrence.targets));
        }

        for group in run.chunk_by(|a, b| a.hash == b.hash && a.targets == b.targets) {
            self.move_to_new_part(group);
        }
    }

    /// Moves symbols of one part to a new one.
    fn move_to_new_part(&mut self, group: &[Occurrence<'_>]) {
        let new_part = self.sizes.len();
        let old_size = &mut self.sizes[group[0].part];
        *old_size -= group.len();
        self.num_nonempty += usize::from(*old_size != 0);
        self.sizes.push(group.len());

        for occurrence in group {
            self.part_of[occurrence.symbol] = new_part;
        }
    }
}

/// Splits the symbols into the largest parts whose symbols have the same targets in every state, and returns the part
/// of each symbol.
fn refine(delta: &Delta, symbols: &[Symbol]) -> Vec<usize> {
    let mut partition = SymbolPartition::new(symbols.len());
    let mut occurrences = Vec::new();

    for post in delta.posts() {
        if partition.has_only_singletons() {
            break;
        }

        occurrences.clear();
        occurrences.extend(
            find_symbols(symbols, post)
                .map(|(symbol, targets)| Occurrence {
                    part: partition.part_of[symbol],
                    hash: 0,
                    targets,
                    symbol,
                })
                .filter(|occurrence| partition.sizes[occurrence.part] > 1),
        );
        occurrences.sort_unstable_by_key(|occurrence| occurrence.part);

        for run in occurrences.chunk_by_mut(|a, b| a.part == b.part) {
            partition.split(run);
        }
    }

    partition.part_of
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::Nfa;
    use crate::delta::Entry;

    /// The classes by comparing the targets of every symbol in all states.
    fn expected_classes(nfa: &Nfa, symbols: &BTreeSet<Symbol>) -> Vec<Vec<Symbol>> {
        let mut classes = BTreeMap::<Vec<&[State]>, Vec<Symbol>>::new();

        for &symbol in symbols {
            let targets = nfa.states().map(|state| nfa.delta[state].targets(symbol));
            classes.entry(targets.collect()).or_default().push(symbol);
        }

        let mut classes = classes.into_values().collect::<Vec<_>>();
        classes.sort();

        classes
    }

    fn classes(classes: &SymbolClasses) -> Vec<Vec<Symbol>> {
        (0..classes.len())
            .map(|class| classes.members(ClassId::from(class)).to_vec())
            .collect()
    }

    /// A few symbols from a wide or a narrow range, most of them copies of others.
    fn random_nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
        let range = [8, 200, 100_000, u32::MAX][rng.random_range(0..4)];
        let mut nfa = Nfa::new();

        for _ in 0..rng.random_range(1..5) {
            let copies = (0..rng.random_range(1..4))
                .map(|_| Symbol::new(rng.random_range(0..range)))
                .collect::<Vec<_>>();

            for _ in 0..rng.random_range(1..8) {
                let [source, target] = [0; 2].map(|_| State::from(rng.random_range(0..5)));

                for &symbol in &copies {
                    if rng.random_ratio(19, 20) {
                        nfa.delta.insert(source, symbol, target);
                    }
                }
            }
        }

        nfa
    }

    #[test]
    fn random_classes() {
        for seed in 0..500 {
            let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
            let symbols = nfa
                .delta
                .used_keys()
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();

            let all = SymbolClasses::new(&nfa.delta, None);
            assert_eq!(classes(&all), expected_classes(&nfa, &symbols));
            assert!(
                all.iter()
                    .map(|(symbol, _)| symbol)
                    .eq(symbols.iter().copied())
            );
            assert!(
                all.iter()
                    .all(|(symbol, class)| all.members(class).contains(&symbol))
            );

            let kept = symbols.iter().copied().step_by(2).collect::<Vec<_>>();
            let some = SymbolClasses::new(&nfa.delta, Some(&kept));
            let kept = kept.into_iter().collect();
            assert_eq!(classes(&some), expected_classes(&nfa, &kept));

            let singletons = SymbolClasses::singletons(&nfa.delta, None);
            assert!(singletons.are_singletons());
            assert_eq!(singletons.len(), symbols.len());
        }
    }

    /// Few symbols and many entries, or the other way round.
    #[test]
    fn random_search() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);

        for _ in 0..500 {
            let [num_symbols, num_entries] = [0; 2].map(|_| [2, 10, 100][rng.random_range(0..3)]);
            let mut pick = |num| {
                (0..num)
                    .map(|_| Symbol::new(rng.random_range(0..200)))
                    .collect::<BTreeSet<_>>()
            };

            let symbols = pick(num_symbols).into_iter().collect::<Vec<_>>();
            let entries = pick(num_entries);
            let mut post: Post = Post::new();

            // Some entries have no targets.
            post.append(
                entries.len(),
                entries.into_iter().map(|symbol| {
                    let targets = &[State::from(1), State::from(4)][..rng.random_range(0..=2)];
                    Entry::from_sorted(symbol, targets)
                }),
            );

            let found = find_symbols(&symbols, &post).collect::<Vec<_>>();
            let expected = symbols
                .iter()
                .enumerate()
                .map(|(index, &symbol)| (index, post.targets(symbol)))
                .filter(|(_, targets)| !targets.is_empty())
                .collect::<Vec<_>>();

            assert_eq!(found, expected);
        }
    }

    #[test]
    fn targets_of_a_state() {
        let [p, q] = [0, 1].map(State::from);
        let mut nfa = Nfa::new();

        for (source, symbol, target) in [(p, 5, p), (p, 6, q), (p, 7, p), (p, 8, q), (q, 8, p)] {
            nfa.delta.insert(source, Symbol::new(symbol), target);
        }

        let classes = SymbolClasses::new(&nfa.delta, None);
        assert_eq!(classes.len(), 3);
        assert_eq!(classes.representatives, [5, 6, 8].map(Symbol::new));

        let targets = |state| classes.targets(&nfa.delta[state]).collect::<Vec<_>>();
        assert_eq!(
            targets(p),
            [
                (ClassId(0), &[p][..]),
                (ClassId(1), &[q]),
                (ClassId(2), &[q])
            ]
        );
        assert_eq!(targets(q), [(ClassId(2), &[p][..])]);
    }
}
