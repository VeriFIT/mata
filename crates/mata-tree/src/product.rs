//! Automata that read a tree together.
//!
//! [`common_runs`] finds the pairs of states that the root of a tree can get in two automata, from the leaves on. Two
//! rules with the same symbol meet once for each of their children, when the pair of its two states is found. The last
//! time, the pairs of all children are there, and the two rules make one of the product.

use std::ops::BitAnd;

use indexmap::IndexSet;
use mata_core::{LimitExceeded, Limits, State, Symbol};
use mata_types::collections::slices::Buckets;
use rustc_hash::{FxBuildHasher, FxHashMap};

use crate::rules::{RuleList, RuleTable, group_by_child};
use crate::{Label, Rule, SymbolPair, Ta, TreeAutomaton, TreeTransducer};

/// Rules with fewer children are searched from the first child on.
const MIN_WIDE: usize = 16;

impl Ta {
    /// The automaton for the trees that both automata accept.
    ///
    /// Its states are pairs of states, all of them on accepting runs. Its symbols have the ranks of this automaton. The
    /// other one may give a symbol another rank, and then there is no tree with it that both accept.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn intersection(&self, other: &Ta) -> Ta {
        Limits::unlimited(|limits| self.intersection_within(other, limits))
    }

    /// The automaton that [`intersection`](Ta::intersection) gives, unless it takes too many pairs of states.
    ///
    /// The limits hold for all pairs that the root of a tree can get and for the rules between them. The result has
    /// only those on accepting runs, so it can be smaller.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or rules than `limits` allow.
    pub fn intersection_within(&self, other: &Ta, limits: &Limits) -> Result<Ta, LimitExceeded> {
        let mut rules = RuleList::new();
        let pairs = common_runs(self, other, |label: Symbol, children, target| {
            rules.push(label, children.iter().copied(), target);
            limits.check_size(target.index() + 1, rules.len())
        })?;

        let alphabet = self.alphabet().clone();

        Ok(trimmed_product(self, other, &pairs, rules, alphabet))
    }
}

/// `&a & &b` is [`intersection`](Ta::intersection).
///
/// The left side may also be owned, so a result can be used at once. There is no `|`, as a [`union`](Ta::union) fails
/// if a symbol has two ranks.
///
/// ```
/// use mata_tree::{RankError, Rule, Ta, Tree};
///
/// let mut left = Ta::new();
/// left.insert(Rule::leaf('a', 0))?;
/// left.insert(Rule::leaf('b', 0))?;
/// left.insert_final(0);
///
/// let mut right = Ta::new();
/// right.insert(Rule::leaf('b', 0))?;
/// right.insert_final(0);
///
/// assert_eq!((&left & &right).find_tree(), Some(Tree::leaf('b')));
/// # Ok::<(), RankError>(())
/// ```
impl BitAnd<&Ta> for &Ta {
    type Output = Ta;

    fn bitand(self, other: &Ta) -> Ta {
        self.intersection(other)
    }
}

/// `a & &b` is [`intersection`](Ta::intersection).
impl BitAnd<&Ta> for Ta {
    type Output = Ta;

    fn bitand(self, other: &Ta) -> Ta {
        &self & other
    }
}

impl TreeTransducer {
    /// The automaton for the trees into which the transducer turns the trees that `input` accepts.
    ///
    /// Its states are pairs of states, all of them on accepting runs. Its symbols have the ranks of those that the
    /// transducer writes.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn apply(&self, input: &Ta) -> Ta {
        Limits::unlimited(|limits| self.apply_within(input, limits))
    }

    /// The automaton that [`apply`](TreeTransducer::apply) gives, unless it takes too many pairs of states.
    ///
    /// The limits hold for all pairs that the root of a tree can get and for the rules between them. The result has
    /// only those on accepting runs, so it can be smaller.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or rules than `limits` allow.
    pub fn apply_within(&self, input: &Ta, limits: &Limits) -> Result<Ta, LimitExceeded> {
        let mut rules = RuleList::new();
        // Rules that read different symbols can write the same one.
        let mut table = RuleTable::default();
        let pairs = common_runs(input, self, |label: SymbolPair, children, target| {
            table.insert(&mut rules, Rule::new(label.output, children, target));
            limits.check_size(target.index() + 1, rules.len())
        })?;

        let alphabet = self.alphabet().output.clone();

        Ok(trimmed_product(input, self, &pairs, rules, alphabet))
    }
}

/// Pairs of a state of the left and one of the right automaton, numbered in their order.
type Pairs = IndexSet<(State, State), FxBuildHasher>;

/// The automaton whose states are `pairs`, without those that are on no accepting run.
fn trimmed_product(
    left: &Ta,
    right: &TreeAutomaton<impl Label>,
    pairs: &Pairs,
    rules: RuleList<Symbol>,
    alphabet: <Symbol as Label>::Alphabet,
) -> Ta {
    let is_final = |(first, second): &(State, State)| {
        left.finals.contains(first) && right.finals.contains(second)
    };
    let finals = State::first(pairs.len())
        .zip(pairs)
        .filter(|(_, pair)| is_final(pair))
        .map(|(state, _)| state)
        .collect();

    let mut product = Ta::from_parts(pairs.len(), finals, rules, alphabet);
    product.trim();

    product
}

/// Finds the pairs of states that the root of some tree can get in the two automata.
///
/// Each pair gets the next number. Calls `on_rule` once for every two rules that can be used at the same node of such a
/// tree, with the label of the right one, the numbers of the pairs of its children and the number of the pair of
/// targets. A new pair is the target of the rule that leads to it at once. The search ends at the first error of
/// `on_rule`.
pub(crate) fn common_runs<L: Label, E>(
    left: &Ta,
    right: &TreeAutomaton<L>,
    mut on_rule: impl FnMut(L, &[State], State) -> Result<(), E>,
) -> Result<Pairs, E> {
    let left_children = left.rules.numbers().flat_map(|number| {
        let children = left.rules.children(number).iter().enumerate();
        children.map(move |(position, child)| (child.index(), (number, position)))
    });
    let left_by_child = Buckets::from_items(left.num_states(), left_children);

    let right_by_child = group_by_child(right.num_states(), &right.rules, L::read);

    let mut right_leaves = FxHashMap::<Symbol, Vec<_>>::default();

    for rule in right.rules().filter(|rule| rule.children.is_empty()) {
        right_leaves
            .entry(rule.label.read())
            .or_default()
            .push((rule.label, rule.target));
    }

    let mut pairs = Pairs::default();
    let state_of = |pairs: &mut Pairs, pair| State::from_index(pairs.insert_full(pair).0);

    for rule in left.rules().filter(|rule| rule.children.is_empty()) {
        for &(label, target) in right_leaves.get(&rule.label).into_iter().flatten() {
            let target = state_of(&mut pairs, (rule.target, target));
            on_rule(label, &[], target)?;
        }
    }

    let mut children = Vec::new();
    let mut num_done = 0;

    while let Some(&(first, second)) = pairs.get_index(num_done) {
        for &(left_number, position) in left_by_child.get(first.index()) {
            let left_rule = left.rules.get(left_number);
            let rank = left_rule.children.len();
            let Some(group) = right_by_child[second].get(&(left_rule.label, position)) else {
                continue;
            };

            for &right_number in group {
                let right_rule = right.rules.get(right_number);

                if right_rule.children.len() != rank {
                    break;
                }

                // Two rules meet once for each of their children. The last time, all pairs of children are done.
                let done_pair = |index: usize| {
                    let children = (left_rule.children[index], right_rule.children[index]);
                    let is_done =
                        |&pair: &usize| pair < num_done || pair == num_done && index <= position;

                    pairs.get_index_of(&children).filter(is_done)
                };

                if rank >= MIN_WIDE
                    && !by_distance(position, rank).all(|index| done_pair(index).is_some())
                {
                    continue;
                }

                children.clear();
                children.extend((0..rank).map_while(done_pair).map(State::from_index));

                if children.len() == rank {
                    let target = state_of(&mut pairs, (left_rule.target, right_rule.target));
                    on_rule(right_rule.label, &children, target)?;
                }
            }
        }

        num_done += 1;
    }

    Ok(pairs)
}

/// The positions of the other children, the nearest ones first.
///
/// Each time that two rules meet, one more pair of children is done. A search from there for one that is not done takes
/// `n log n` steps in all meetings together if there are `n` children, and one from the first child up to `n^2`.
fn by_distance(position: usize, rank: usize) -> impl Iterator<Item = usize> {
    (1..rank).flat_map(move |distance| {
        let before = position.checked_sub(distance);
        let after = Some(position + distance).filter(|&after| after < rank);

        before.into_iter().chain(after)
    })
}
