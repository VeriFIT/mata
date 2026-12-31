//! The rules of tree automata, what they read and write, and lists and tables of them.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Debug;
use std::hash::{BuildHasher, Hash};
use std::iter;

use hashbrown::HashTable;
use mata_core::{State, Symbol};
use mata_types::collections::slices::Slices;
use mata_types::number;
use rustc_hash::FxBuildHasher;

use crate::{RankError, RankedAlphabet, RankedSymbol, TreeFormat};

/// A rule of a tree automaton, or of a transducer if its label is a [`SymbolPair`].
///
/// A node with the symbol gets the target if its children, from left to right, have the given states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rule<'a, L = Symbol> {
    /// What the rule reads, and writes if it belongs to a transducer.
    pub label: L,
    /// The states of the children.
    pub children: &'a [State],
    /// The state of the node.
    pub target: State,
}

impl<'a, L> Rule<'a, L> {
    /// The rule `label(children) -> target`.
    #[inline]
    #[must_use]
    pub fn new(label: L, children: &'a [State], target: impl Into<State>) -> Rule<'a, L> {
        Rule {
            label,
            children,
            target: target.into(),
        }
    }

    /// The rule `label -> target` for leaves.
    #[inline]
    #[must_use]
    pub fn leaf(label: L, target: impl Into<State>) -> Rule<'a, L> {
        Rule::new(label, &[], target)
    }

    /// The rule with its label in the type of an automaton.
    #[inline]
    pub(crate) fn labelled<M>(self) -> Rule<'a, M>
    where
        L: Into<M>,
    {
        Rule {
            label: self.label.into(),
            children: self.children,
            target: self.target,
        }
    }
}

/// What a rule reads and writes at a node, a [`Symbol`] of an automaton or a [`SymbolPair`] of a transducer.
///
/// An automaton writes nothing. Where a label has to say what it writes, that is the symbol that it reads.
pub trait Label: Copy + Debug + Eq + Ord + Hash + Send + Sync + 'static {
    /// The ranks of the symbols.
    type Alphabet: Clone + Debug + Default + PartialEq + Eq;

    /// How automata with such labels are printed.
    const FORMAT: TreeFormat;

    /// The label that reads `read` and writes `written`, which an automaton ignores.
    #[must_use]
    fn from_symbols(read: Symbol, written: Symbol) -> Self;

    /// The symbol that the rule reads.
    #[must_use]
    fn read(self) -> Symbol;

    /// The symbol that the rule writes.
    #[must_use]
    fn written(self) -> Symbol;

    /// Adds the symbols of a rule for nodes with `rank` children to the alphabet.
    ///
    /// # Errors
    ///
    /// [`RankError`] if a symbol has another rank already. The alphabet stays as it is then.
    fn declare(self, rank: usize, alphabet: &mut Self::Alphabet) -> Result<(), RankError>;
}

impl Label for Symbol {
    type Alphabet = RankedAlphabet;

    const FORMAT: TreeFormat = TreeFormat::Automaton;

    #[inline]
    fn from_symbols(read: Symbol, _: Symbol) -> Symbol {
        read
    }

    #[inline]
    fn read(self) -> Symbol {
        self
    }

    #[inline]
    fn written(self) -> Symbol {
        self
    }

    #[inline]
    fn declare(self, rank: usize, alphabet: &mut RankedAlphabet) -> Result<(), RankError> {
        alphabet.insert(RankedSymbol::new(self, rank)).map(|_| ())
    }
}

/// The alphabets of a transducer. A symbol may have one rank where it is read and another one where it is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackAlphabets {
    /// The symbols that the transducer reads.
    pub input: RankedAlphabet,
    /// The symbols that the transducer writes.
    pub output: RankedAlphabet,
}

/// The symbols of a rule of a transducer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolPair {
    /// The symbol that the rule reads.
    pub input: Symbol,
    /// The symbol that the rule writes.
    pub output: Symbol,
}

impl SymbolPair {
    /// The label of a rule that reads `input` and writes `output`.
    #[inline]
    #[must_use]
    pub fn new(input: impl Into<Symbol>, output: impl Into<Symbol>) -> SymbolPair {
        SymbolPair {
            input: input.into(),
            output: output.into(),
        }
    }
}

/// For labels written by hand, such as `('a', 'b')`.
impl<I: Into<Symbol>, O: Into<Symbol>> From<(I, O)> for SymbolPair {
    fn from((input, output): (I, O)) -> SymbolPair {
        SymbolPair::new(input, output)
    }
}

impl Label for SymbolPair {
    type Alphabet = TrackAlphabets;

    const FORMAT: TreeFormat = TreeFormat::Transducer;

    #[inline]
    fn from_symbols(read: Symbol, written: Symbol) -> SymbolPair {
        SymbolPair::new(read, written)
    }

    #[inline]
    fn read(self) -> Symbol {
        self.input
    }

    #[inline]
    fn written(self) -> Symbol {
        self.output
    }

    fn declare(self, rank: usize, alphabet: &mut TrackAlphabets) -> Result<(), RankError> {
        let symbols = [self.input, self.output].map(|symbol| RankedSymbol::new(symbol, rank));
        let ranks = [
            alphabet.input.rank(self.input),
            alphabet.output.rank(self.output),
        ];

        for (symbol, known) in symbols.into_iter().zip(ranks) {
            if let Some(known) = known.filter(|&known| known != rank) {
                return Err(RankError::Transducer { symbol, known });
            }
        }

        // Nearly all rules have only known symbols.
        if ranks.contains(&None) {
            alphabet.input.insert(symbols[0])?;
            alphabet.output.insert(symbols[1])?;
        }

        Ok(())
    }
}

/// Whether no two of the given rules have the same label and the same children.
pub fn have_distinct_left_sides<'a, L: Label>(
    rules: impl IntoIterator<Item = Rule<'a, L>>,
) -> bool {
    let rules = rules.into_iter();
    let mut left_sides = HashSet::with_capacity_and_hasher(rules.size_hint().0, FxBuildHasher);

    rules
        .map(|rule| (rule.label, rule.children))
        .all(|left_side| left_sides.insert(left_side))
}

number! {
    /// A rule, by its position among the rules of an automaton.
    pub(crate) RuleNumber
}

/// Rules one after the other. The children of all of them share one vector.
#[derive(Clone, Debug)]
pub(crate) struct RuleList<L> {
    labels: Vec<L>,
    targets: Vec<State>,
    children: Slices<State>,
}

impl<L: Copy> RuleList<L> {
    pub(crate) fn new() -> RuleList<L> {
        RuleList {
            labels: Vec::new(),
            targets: Vec::new(),
            children: Slices::new(),
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.labels.len()
    }

    #[inline]
    pub(crate) fn get(&self, number: RuleNumber) -> Rule<'_, L> {
        let index = number.index();
        Rule::new(
            self.labels[index],
            self.children.get(index),
            self.targets[index],
        )
    }

    #[inline]
    pub(crate) fn label(&self, number: RuleNumber) -> L {
        self.labels[number.index()]
    }

    #[inline]
    pub(crate) fn target(&self, number: RuleNumber) -> State {
        self.targets[number.index()]
    }

    #[inline]
    pub(crate) fn children(&self, number: RuleNumber) -> &[State] {
        self.children.get(number.index())
    }

    pub(crate) fn numbers(&self) -> impl ExactSizeIterator<Item = RuleNumber> + Clone + use<L> {
        self.numbers_from(0)
    }

    /// The numbers of the rules without the first ones.
    fn numbers_from(
        &self,
        first: usize,
    ) -> impl ExactSizeIterator<Item = RuleNumber> + Clone + use<L> {
        (first..self.len()).map(RuleNumber::from)
    }

    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = Rule<'_, L>> + Clone {
        iter::zip(&self.labels, &self.targets)
            .zip(self.children.iter())
            .map(|((&label, &target), children)| Rule::new(label, children, target))
    }

    /// Adds a rule at the end. Its children come from an iterator, so that they can be renamed on the way.
    #[inline]
    pub(crate) fn push(
        &mut self,
        label: L,
        children: impl IntoIterator<Item = State>,
        target: State,
    ) {
        self.labels.push(label);
        self.targets.push(target);
        self.children.push(children);
    }

    /// The same rules with other labels.
    pub(crate) fn map_labels(&self, label: impl FnMut(L) -> L) -> RuleList<L> {
        RuleList {
            labels: self.labels.iter().copied().map(label).collect(),
            targets: self.targets.clone(),
            children: self.children.clone(),
        }
    }

    /// Makes room for more rules, but not for their children.
    pub(crate) fn reserve(&mut self, additional: usize) {
        self.labels.reserve(additional);
        self.targets.reserve(additional);
        self.children.reserve(additional);
    }
}

/// The first rules of a list by their hashes, which finds repeated rules.
///
/// Most algorithms add only new rules, so the table gets them once somebody asks for one.
/// This is faster than an `IndexSet` of rules with their own children.
#[derive(Clone, Debug, Default)]
pub(crate) struct RuleTable {
    numbers: HashTable<RuleNumber>,
}

impl RuleTable {
    /// Whether `rules`, of which the table has the first ones, contains `rule`.
    pub(crate) fn contains<L: Copy + Eq + Hash>(
        &self,
        rules: &RuleList<L>,
        rule: Rule<'_, L>,
    ) -> bool {
        let known = self
            .numbers
            .find(hash(rule), |&number| rules.get(number) == rule);

        known.is_some()
            || rules
                .numbers_from(self.numbers.len())
                .any(|number| rules.get(number) == rule)
    }

    /// Adds `rule` to `rules`, of which the table has the first ones, unless it is there. Returns whether it is new.
    pub(crate) fn insert<L: Copy + Eq + Hash>(
        &mut self,
        rules: &mut RuleList<L>,
        rule: Rule<'_, L>,
    ) -> bool {
        self.update(rules);
        let is_new = !self.contains(rules, rule);

        if is_new {
            rules.push(rule.label, rule.children.iter().copied(), rule.target);
        }

        is_new
    }

    /// Adds all rules that the table does not have yet.
    fn update(&mut self, rules: &RuleList<impl Copy + Eq + Hash>) {
        for number in rules.numbers_from(self.numbers.len()) {
            let rule = rules.get(number);

            self.numbers
                .insert_unique(hash(rule), number, |&number| hash(rules.get(number)));
        }
    }
}

fn hash(rule: Rule<'_, impl Hash>) -> u64 {
    FxBuildHasher.hash_one(rule)
}

/// The rules of each state by a key, for example those with the state as their target by their symbols.
pub(crate) type RuleGroups<K> = Vec<BTreeMap<K, Vec<RuleNumber>>>;

/// The groups of the given rules, where a rule can be in several ones. They keep the order of the rules.
pub(crate) fn group_rules<K: Ord>(
    num_states: usize,
    rules: impl Iterator<Item = (State, K, RuleNumber)>,
) -> RuleGroups<K> {
    let mut groups = RuleGroups::new();
    groups.resize_with(num_states, BTreeMap::new);

    for (state, key, rule) in rules {
        groups[state].entry(key).or_default().push(rule);
    }

    groups
}

/// The groups of all rules by the state of a child, and by a key of the label with the position of the child.
pub(crate) fn group_by_child<L: Copy, K: Copy + Ord>(
    num_states: usize,
    rules: &RuleList<L>,
    key_of: impl Fn(L) -> K,
) -> RuleGroups<(K, usize)> {
    let children = rules.numbers().flat_map(|rule| {
        let key = key_of(rules.label(rule));
        let children = rules.children(rule).iter().enumerate();

        children.map(move |(position, &child)| (child, (key, position), rule))
    });

    group_rules(num_states, children)
}

/// How many children of each rule have a state that no tree has got yet, for a search from the leaves.
#[derive(Clone, Debug)]
pub(crate) struct MissingChildren(Vec<usize>);

impl MissingChildren {
    pub(crate) fn new(rules: &RuleList<impl Copy>) -> MissingChildren {
        MissingChildren(rules.iter().map(|rule| rule.children.len()).collect())
    }

    /// Notes that a tree has got the state of one more child of `rule`.
    #[inline]
    pub(crate) fn reach(&mut self, rule: RuleNumber) {
        self.0[rule] -= 1;
    }

    /// Whether there are trees for all children of `rule`.
    #[inline]
    pub(crate) fn has_none(&self, rule: RuleNumber) -> bool {
        self.0[rule] == 0
    }
}
