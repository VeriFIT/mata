//! Tree automata as lists of rules, with their runs on trees, their unions, and the states on accepting runs.

use std::collections::{BTreeMap, BTreeSet};
use std::{iter, mem};

use fixedbitset::FixedBitSet;
use mata_core::delta::StateUnion;
use mata_core::{LimitExceeded, Limits, Renaming, State, StateSet, Symbol};
use mata_types::collections::slices::Buckets;
use rustc_hash::FxHashSet;

use crate::rules::{
    MissingChildren, Rule, RuleList, RuleNumber, RuleTable, have_distinct_left_sides,
};
use crate::{Label, RankError, SymbolPair, TrackAlphabets, Tree};

/// A bottom-up automaton whose rules carry labels of the type `L`, a [`Ta`] or a [`TreeTransducer`].
///
/// The states are numbered from 0 to `num_states() - 1`. Every rule is there once, and every symbol has one rank.
#[derive(Clone, Debug)]
pub struct TreeAutomaton<L: Label = Symbol> {
    pub(crate) finals: BTreeSet<State>,
    pub(crate) rules: RuleList<L>,
    table: RuleTable,
    pub(crate) alphabet: L::Alphabet,
    num_states: usize,
}

/// A nondeterministic bottom-up automaton on ranked trees.
///
/// ```
/// use mata_tree::{Rule, Ta};
/// use mata_core::State;
///
/// let q = State::from(3);
/// let mut automaton = Ta::new();
/// assert_eq!(automaton.insert(Rule::leaf('a', q)), Ok(true));
/// assert_eq!(automaton.insert(Rule::new('f', &[q, q], q)), Ok(true));
/// assert_eq!(automaton.insert(Rule::leaf('a', q)), Ok(false));
///
/// assert_eq!(automaton.num_states(), 4);
/// assert_eq!(automaton.rules().map(|rule| rule.children.len()).sum::<usize>(), 2);
///
/// // The symbol f has two children already.
/// assert!(automaton.insert(Rule::leaf('f', q)).is_err());
/// ```
pub type Ta = TreeAutomaton<Symbol>;

/// A nondeterministic bottom-up transducer of ranked trees that keeps their shape.
///
/// It turns a tree into every tree that a run with a final state at the root can write.
///
/// ```
/// use mata_tree::{RankError, Rule, Ta, Tree, TreeTransducer};
/// use mata_core::State;
///
/// // Turns the leaves a into b.
/// let q = State::from(0);
/// let mut transducer = TreeTransducer::new();
/// transducer.insert(Rule::leaf(('a', 'b'), q))?;
/// transducer.insert(Rule::new(('f', 'f'), &[q, q], q))?;
/// transducer.insert_final(q);
///
/// // Accepts only the tree f(a, a).
/// let mut input = Ta::new();
/// input.insert(Rule::leaf('a', q))?;
/// input.insert(Rule::new('f', &[q, q], 1))?;
/// input.insert_final(1);
///
/// let output = transducer.apply(&input);
/// assert_eq!(output.find_tree(), Some(Tree::new('f', [Tree::leaf('b'), Tree::leaf('b')])));
/// # Ok::<(), RankError>(())
/// ```
pub type TreeTransducer = TreeAutomaton<SymbolPair>;

impl<L: Label> TreeAutomaton<L> {
    /// An automaton without states, which accepts nothing.
    #[must_use]
    pub fn new() -> TreeAutomaton<L> {
        TreeAutomaton::with_alphabet(L::Alphabet::default())
    }

    /// An automaton without states whose symbols have the ranks of `alphabet`.
    #[must_use]
    pub fn with_alphabet(alphabet: L::Alphabet) -> TreeAutomaton<L> {
        TreeAutomaton {
            finals: BTreeSet::new(),
            rules: RuleList::new(),
            table: RuleTable::default(),
            alphabet,
            num_states: 0,
        }
    }

    /// The automaton with the given parts, whose rules are all different and have only its symbols and states.
    pub(crate) fn from_parts(
        num_states: usize,
        finals: BTreeSet<State>,
        rules: RuleList<L>,
        alphabet: L::Alphabet,
    ) -> TreeAutomaton<L> {
        TreeAutomaton {
            finals,
            rules,
            table: RuleTable::default(),
            alphabet,
            num_states,
        }
    }

    /// The number of states.
    #[inline]
    #[must_use]
    pub fn num_states(&self) -> usize {
        self.num_states
    }

    /// The states in increasing order.
    pub fn states(&self) -> impl ExactSizeIterator<Item = State> + Clone + use<L> {
        State::first(self.num_states)
    }

    /// Adds a state without rules and returns it.
    ///
    /// # Panics
    ///
    /// If the automaton has [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_state(&mut self) -> State {
        let state = State::from_index(self.num_states);
        self.num_states += 1;

        state
    }

    /// Adds states without rules until there are at least `num_states`.
    ///
    /// # Panics
    ///
    /// If `num_states` is more than [`MAX_STATES`](State::MAX_STATES).
    #[doc(hidden)]
    pub fn reserve_states(&mut self, num_states: usize) {
        State::assert_states(num_states);

        self.num_states = self.num_states.max(num_states);
    }

    /// The states that accept a tree at its root.
    #[must_use]
    pub fn finals(&self) -> &BTreeSet<State> {
        &self.finals
    }

    /// Whether one of `states` accepts a tree at its root.
    pub(crate) fn is_accepting(&self, states: &[State]) -> bool {
        states.iter().any(|state| self.finals.contains(state))
    }

    /// Makes a state final, and adds it with all smaller ones if the automaton does not have it. Returns whether it was
    /// not final before.
    pub fn insert_final(&mut self, state: impl Into<State>) -> bool {
        let state = state.into();
        self.reserve_up_to(state);

        self.finals.insert(state)
    }

    /// The ranks of the symbols, also of those without rules.
    #[must_use]
    pub fn alphabet(&self) -> &L::Alphabet {
        &self.alphabet
    }

    /// The number of rules.
    #[must_use]
    pub fn num_rules(&self) -> usize {
        self.rules.len()
    }

    /// The rules in the order in which they were added.
    pub fn rules(&self) -> impl ExactSizeIterator<Item = Rule<'_, L>> + Clone {
        self.rules.iter()
    }

    /// Whether the two automata have the same rules, in any order, and final states with the same numbers.
    #[must_use]
    pub fn is_identical(&self, other: &TreeAutomaton<L>) -> bool {
        self.finals == other.finals
            && self.rules().collect::<FxHashSet<_>>() == other.rules().collect()
    }

    /// Whether the automaton has `rule`.
    #[must_use]
    pub fn contains(&self, rule: Rule<'_, impl Into<L>>) -> bool {
        self.table.contains(&self.rules, rule.labelled())
    }

    /// Adds a rule with all of its states and says whether it is new.
    ///
    /// The automaton gets the states below those of the rule too, and most operations need memory for each of them.
    ///
    /// # Errors
    ///
    /// [`RankError`] if a symbol of the rule has another rank already. The automaton stays as it is then.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) rules.
    pub fn insert(&mut self, rule: Rule<'_, impl Into<L>>) -> Result<bool, RankError> {
        let rule = rule.labelled();
        self.declare(rule)?;

        Ok(self.table.insert(&mut self.rules, rule))
    }

    /// Adds a rule that the automaton does not have, without a check of this. It is faster than
    /// [`insert`](TreeAutomaton::insert).
    ///
    /// A repeated rule changes nothing about the language, but the automaton keeps it.
    ///
    /// # Errors
    ///
    /// [`RankError`] if a symbol of the rule has another rank already. The automaton stays as it is then.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) rules.
    #[doc(hidden)]
    #[inline]
    pub fn insert_distinct(&mut self, rule: Rule<'_, L>) -> Result<(), RankError> {
        self.declare(rule)?;
        self.rules
            .push(rule.label, rule.children.iter().copied(), rule.target);

        Ok(())
    }

    /// Adds the symbols and the states of a rule.
    #[inline]
    fn declare(&mut self, rule: Rule<'_, L>) -> Result<(), RankError> {
        rule.label
            .declare(rule.children.len(), &mut self.alphabet)?;

        let states = rule.children.iter().copied();
        self.reserve_up_to(states.fold(rule.target, State::max));

        Ok(())
    }

    /// Adds `state` and all smaller ones.
    #[inline]
    fn reserve_up_to(&mut self, state: State) {
        // A state that was made without a check can have the number that is no state.
        assert!(
            state.index() < State::MAX_STATES,
            "a state of an automaton has a number"
        );

        self.num_states = self.num_states.max(state.index() + 1);
    }

    /// Makes room for more rules.
    #[doc(hidden)]
    pub fn reserve_rules(&mut self, additional: usize) {
        self.rules.reserve(additional);
    }
}

impl<L: Label> TreeAutomaton<L> {
    /// Removes the states that are on no accepting run and returns the new numbers of the others.
    ///
    /// The rules that stay are sorted by their targets. The ranks of all symbols stay too.
    pub fn trim(&mut self) -> Renaming {
        let by_target = self.rules_by_target();
        let renaming = Renaming::keeping(&self.useful_states(&by_target));
        let new_state = |&state: &State| renaming.get(state);
        let mut rules = RuleList::new();

        for (target, new_target) in &renaming {
            for &rule in by_target.get(target.index()) {
                let children = self.rules.children(rule);

                if children.iter().all(|child| new_state(child).is_some()) {
                    rules.push(
                        self.rules.label(rule),
                        children.iter().filter_map(new_state),
                        new_target,
                    );
                }
            }
        }

        let finals = self.finals.iter().filter_map(new_state).collect();

        *self = TreeAutomaton::from_parts(
            renaming.num_new_states(),
            finals,
            rules,
            mem::take(&mut self.alphabet),
        );

        renaming
    }

    /// The rules of each target, in their order.
    pub(crate) fn rules_by_target(&self) -> Buckets<RuleNumber> {
        let rules = self.rules.numbers();
        let rules = rules.map(|number| (self.rules.target(number).index(), number));

        Buckets::from_items(self.num_states(), rules)
    }

    /// The rules with each state among their children, once for each child that has the state.
    pub(crate) fn rules_by_child(&self) -> Buckets<RuleNumber> {
        let rules = self.rules.numbers().flat_map(|number| {
            let children = self.rules.children(number).iter();
            children.map(move |child| (child.index(), number))
        });

        Buckets::from_items(self.num_states(), rules)
    }

    /// For each state, whether it is on an accepting run.
    fn useful_states(&self, by_target: &Buckets<RuleNumber>) -> Vec<bool> {
        let generators = self.generators();
        let mut is_useful = vec![false; self.num_states()];
        let mut stack = self.finals.iter().copied().collect::<Vec<_>>();

        while let Some(state) = stack.pop() {
            if generators[state].is_none() || is_useful[state] {
                continue;
            }

            is_useful[state] = true;

            for &rule in by_target.get(state.index()) {
                let children = self.rules.children(rule);

                if children.iter().all(|child| generators[*child].is_some()) {
                    stack.extend(children.iter().filter(|child| !is_useful[**child]));
                }
            }
        }

        is_useful
    }

    /// For each state that some tree gets, the first rule that a search from the leaves gets it by.
    ///
    /// The children of this rule were found before the state.
    fn generators(&self) -> Vec<Option<RuleNumber>> {
        let by_child = self.rules_by_child();
        let mut missing = MissingChildren::new(&self.rules);
        let mut generators = vec![None; self.num_states()];
        let mut found = Vec::new();

        let mut generate = |rule: RuleNumber, found: &mut Vec<State>| {
            let target = self.rules.target(rule);
            let generator = &mut generators[target];

            if generator.is_none() {
                *generator = Some(rule);
                found.push(target);
            }
        };

        for rule in self.rules.numbers() {
            if missing.has_none(rule) {
                generate(rule, &mut found);
            }
        }

        let mut num_done = 0;

        while let Some(state) = found.get(num_done) {
            num_done += 1;

            for &rule in by_child.get(state.index()) {
                missing.reach(rule);

                if missing.has_none(rule) {
                    generate(rule, &mut found);
                }
            }
        }

        generators
    }
}

impl Ta {
    /// The states that the root of `tree` can get. For a node inside of a tree, call it on the subtree there.
    ///
    /// The set is empty if the tree has a symbol that the automaton does not have, or one with another rank.
    #[must_use]
    pub fn evaluate(&self, tree: &Tree) -> StateSet {
        let mut finder = PostFinder::new(self);
        // The states of the subtrees that still have no parent.
        let mut states = Vec::<Vec<State>>::new();

        for node in tree.nodes() {
            let first_child = states.len() - node.rank;
            let children = states[first_child..].iter().map(Vec::as_slice);
            let targets = finder.targets(node.symbol, children);

            if targets.is_empty() {
                return StateSet::default();
            }

            states.truncate(first_child);
            states.push(targets.to_vec());
        }

        states[0].iter().copied().collect()
    }

    /// Whether the root of `tree` can get a final state.
    #[must_use]
    pub fn accepts(&self, tree: &Tree) -> bool {
        self.evaluate(tree)
            .iter()
            .any(|state| self.finals.contains(&state))
    }

    /// Whether the automaton accepts no tree.
    #[must_use]
    pub fn is_lang_empty(&self) -> bool {
        let generators = self.generators();
        self.finals.iter().all(|state| generators[*state].is_none())
    }

    /// A tree that the automaton accepts, or `None` if there is no such tree.
    ///
    /// The tree can have exponentially more nodes than the automaton has states, as equal parts of it are not shared.
    /// [`find_tree_within`](Ta::find_tree_within) takes a limit.
    #[must_use]
    pub fn find_tree(&self) -> Option<Tree> {
        Limits::unlimited(|limits| self.find_tree_within(limits))
    }

    /// The tree that [`find_tree`](Ta::find_tree) gives, unless it has more nodes than `limits` allow.
    ///
    /// ```
    /// use mata_tree::{RankError, Rule, Ta};
    /// use mata_core::{LimitExceeded, Limits, State};
    ///
    /// // The only tree has the binary symbol on 20 levels, and so 2^21 - 1 nodes.
    /// let mut automaton = Ta::new();
    /// automaton.insert(Rule::leaf('a', 0))?;
    ///
    /// for level in 0..20 {
    ///     automaton.insert(Rule::new('f', &[State::from(level); 2], level + 1))?;
    /// }
    ///
    /// automaton.insert_final(20);
    ///
    /// let limits = Limits::new().max_nodes(1000);
    /// let too_large = LimitExceeded::Nodes { max_nodes: 1000 };
    /// assert_eq!(automaton.find_tree_within(&limits), Err(too_large));
    /// # Ok::<(), RankError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the tree would have more nodes than `limits` allow. The language is not empty then.
    pub fn find_tree_within(&self, limits: &Limits) -> Result<Option<Tree>, LimitExceeded> {
        let generators = self.generators();
        let mut finals = self.finals.iter().copied();

        finals
            .find(|&state| generators[state].is_some())
            .map(|root| self.generated_tree(&generators, root, limits))
            .transpose()
    }

    /// The tree whose root gets the state `root` by the rules in `generators`.
    fn generated_tree(
        &self,
        generators: &[Option<RuleNumber>],
        root: State,
        limits: &Limits,
    ) -> Result<Tree, LimitExceeded> {
        let node_of = |state: State| {
            let rule = generators[state].expect("the children of a generator have their own");
            (self.rules.label(rule), self.rules.children(rule))
        };

        Tree::unfold(root, node_of, limits)
    }

    /// The automaton that accepts the trees of this one and those of `other`.
    ///
    /// The states of `other` follow those of this automaton in the same order. [`unite`](Ta::unite) does the same in
    /// place.
    ///
    /// ```
    /// use mata_tree::{RankError, Rule, Ta, Tree};
    ///
    /// let only = |leaf: char| -> Result<Ta, RankError> {
    ///     let mut automaton = Ta::new();
    ///     automaton.insert(Rule::leaf(leaf, 0))?;
    ///     automaton.insert_final(0);
    ///     Ok(automaton)
    /// };
    ///
    /// let union = only('a')?.union(&only('b')?)?;
    /// assert_eq!(union.num_states(), 2);
    /// assert_eq!(['a', 'b', 'c'].map(|leaf| union.accepts(&Tree::leaf(leaf))), [true, true, false]);
    /// # Ok::<(), RankError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`RankError`] if a symbol has different ranks in the two automata.
    ///
    /// # Panics
    ///
    /// If the automata have together more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn union(&self, other: &Ta) -> Result<Ta, RankError> {
        let mut union = self.clone();
        union.unite(other.clone())?;

        Ok(union)
    }

    /// Makes the automaton accept the trees of `other` too.
    ///
    /// The states of `other` follow those of this automaton in the same order.
    ///
    /// # Errors
    ///
    /// [`RankError`] if a symbol has different ranks in the two automata. This one stays as it is then.
    ///
    /// # Panics
    ///
    /// If the automata have together more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unite(&mut self, other: Ta) -> Result<(), RankError> {
        let mut alphabet = self.alphabet().clone();

        for symbol in other.alphabet().iter() {
            alphabet.insert(symbol)?;
        }

        if self.num_states() == 0 {
            *self = other;
            self.alphabet = alphabet;

            return Ok(());
        }

        let num_states = self.num_states();
        let shifted = |state: &State| State::from_index(num_states + state.index());

        self.reserve_states(num_states + other.num_states());
        self.alphabet = alphabet;

        self.finals.extend(other.finals().iter().map(shifted));
        self.rules.reserve(other.num_rules());

        for rule in other.rules() {
            let children = rule.children.iter().map(shifted);
            self.rules.push(rule.label, children, shifted(&rule.target));
        }

        Ok(())
    }

    /// Whether every tree has at most one state at its root, which holds if no two rules have the same symbol and
    /// children.
    #[must_use]
    pub fn is_deterministic(&self) -> bool {
        have_distinct_left_sides(self.rules())
    }
}

impl TreeTransducer {
    /// The transducer that turns the outputs of this one into its inputs. The states keep their numbers.
    #[must_use]
    pub fn inverted(&self) -> TreeTransducer {
        let rules = self
            .rules
            .map_labels(|label| SymbolPair::new(label.output, label.input));

        let TrackAlphabets { input, output } = self.alphabet.clone();
        let alphabet = TrackAlphabets {
            input: output,
            output: input,
        };

        TreeAutomaton::from_parts(self.num_states(), self.finals.clone(), rules, alphabet)
    }
}

impl<L: Label> Default for TreeAutomaton<L> {
    fn default() -> TreeAutomaton<L> {
        TreeAutomaton::new()
    }
}

/// Finds the states that a node can get from the sets of states of its children.
#[derive(Clone, Debug)]
pub(crate) struct PostFinder<'a> {
    rules: &'a RuleList<Symbol>,
    leaves: BTreeMap<Symbol, Vec<State>>,
    /// The rules with their symbols by their first child.
    by_first_child: Buckets<(Symbol, RuleNumber)>,
    /// Whether the rules with a first child are sorted by their symbols and children. Most are never looked for.
    is_sorted: Vec<bool>,
    /// The rules that match the first children.
    matching: Vec<RuleNumber>,
    /// A set of states, empty between two calls.
    members: FixedBitSet,
    union: StateUnion,
}

impl<'a> PostFinder<'a> {
    pub(crate) fn new(automaton: &'a Ta) -> PostFinder<'a> {
        let rules = &automaton.rules;
        let by_first_child =
            iter::zip(rules.numbers(), rules.iter()).filter_map(|(number, rule)| {
                let first = rule.children.first()?;
                Some((first.index(), (rule.label, number)))
            });

        PostFinder {
            rules,
            leaves: leaf_targets(automaton),
            by_first_child: Buckets::from_items(automaton.num_states(), by_first_child),
            is_sorted: vec![false; automaton.num_states()],
            matching: Vec::new(),
            members: FixedBitSet::with_capacity(automaton.num_states()),
            union: StateUnion::new(),
        }
    }

    /// The sorted targets of the rules with the symbol `symbol` whose children are in the sets of `children`.
    pub(crate) fn targets<'b>(
        &mut self,
        symbol: Symbol,
        children: impl ExactSizeIterator<Item = &'b [State]> + Clone,
    ) -> &[State] {
        let rank = children.len();
        let mut others = children;
        let Some(first) = others.next() else {
            return self.leaves.get(&symbol).map_or(&[], Vec::as_slice);
        };

        self.matching.clear();

        for &state in first {
            let bucket = self.by_first_child.get_mut(state.index());

            if !self.is_sorted[state] {
                bucket.sort_unstable_by_key(|&(symbol, rule)| (symbol, self.rules.children(rule)));
                self.is_sorted[state] = true;
            }

            let start = bucket.partition_point(|&(other, _)| other < symbol);
            let len = bucket[start..].partition_point(|&(other, _)| other == symbol);
            let rules = &bucket[start..start + len];

            // The other automaton of a search can have another rank for the symbol.
            if let Some(&(_, rule)) = rules.first()
                && self.rules.children(rule).len() != rank
            {
                return &[];
            }

            if can_search(others.clone(), rules.len()) {
                let found = find_matching(self.rules, rules, others.clone());
                self.matching.extend(found);
            } else {
                self.matching.extend(rules.iter().map(|&(_, rule)| rule));
            }
        }

        for (position, set) in (1..).zip(others) {
            if self.matching.is_empty() {
                break;
            }

            self.keep(position, set);
        }

        let targets = self.matching.iter().map(|&rule| self.rules.target(rule));

        self.union.collect(targets)
    }

    /// Drops the matching rules whose child at `position` is not in `set`.
    fn keep(&mut self, position: usize, set: &[State]) {
        for state in set {
            self.members.insert(state.index());
        }

        self.matching.retain(|&rule| {
            let child = self.rules.children(rule)[position];
            self.members.contains(child.index())
        });

        for state in set {
            self.members.remove(state.index());
        }
    }
}

/// The sorted targets of the rules without children, by the symbols.
pub(crate) fn leaf_targets(automaton: &Ta) -> BTreeMap<Symbol, Vec<State>> {
    let mut leaves = BTreeMap::<Symbol, Vec<State>>::new();

    for rule in automaton.rules().filter(|rule| rule.children.is_empty()) {
        leaves.entry(rule.label).or_default().push(rule.target);
    }

    for targets in leaves.values_mut() {
        targets.sort_unstable();
    }

    leaves
}

/// Whether searching for each choice of states in `others` is faster than going through all of `num_rules` rules.
fn can_search<'b>(others: impl ExactSizeIterator<Item = &'b [State]>, num_rules: usize) -> bool {
    let has_others = others.len() > 0;
    let num_left = others.fold(num_rules / 4, |num_left, set| num_left / set.len().max(1));

    has_others && num_left > 0
}

/// The rules whose children after the first one are in `sets`. The rules agree on the first child and are sorted by the
/// others.
fn find_matching<'b>(
    rules: &RuleList<Symbol>,
    sorted: &[(Symbol, RuleNumber)],
    sets: impl Iterator<Item = &'b [State]>,
) -> impl Iterator<Item = RuleNumber> {
    // The rules of each part agree on the children so far.
    let mut parts = vec![sorted];

    for (position, set) in (1..).zip(sets) {
        let child = |&(_, rule): &(Symbol, RuleNumber)| rules.children(rule)[position];
        let num_parts = parts.len();

        for index in 0..num_parts {
            let mut rest = parts[index];

            for &state in set {
                rest = &rest[rest.partition_point(|rule| child(rule) < state)..];
                let (with_state, others) =
                    rest.split_at(rest.partition_point(|rule| child(rule) == state));

                if !with_state.is_empty() {
                    parts.push(with_state);
                }

                rest = others;
            }
        }

        parts.drain(..num_parts);
    }

    parts.into_iter().flatten().map(|&(_, rule)| rule)
}
