//! Inclusion of languages by antichains.
//!
//! The search goes from the leaves of trees to their roots. A node of the search stands for a tree. It has a state that
//! the tree can get in the smaller automaton, and the set of all states that it gets in the bigger one. If the state is
//! final and the set has no final state, only the smaller automaton accepts the tree.
//!
//! A node is covered by another one with the same state and a subset of the set, since everything that can be built on
//! the tree of the first one can be built on that of the second one. Covered nodes are dropped. This is the algorithm
//! of Bouajjani, Habermehl, Holik, Touili and Vojnar, "Antichain-Based Universality and Inclusion Testing over
//! Nondeterministic Finite Tree Automata" (2008).

use std::cmp::Ordering;
use std::mem;
use std::ops::{ControlFlow, Range};

use mata_core::nfa::{Antichain, Macrostate, SearchNode, SetNode};
use mata_core::{LimitExceeded, Limits};
use mata_types::collections::slices::Slices;
use mata_types::number;

use crate::automaton::PostFinder;
use crate::rules::{MissingChildren, Rule, RuleNumber};
use crate::{Ta, Tree};

number! {
    /// A node of the search, by its position.
    NodeNumber
}

/// A rule of the smaller automaton for the root of a tree, with all states that the bigger one gets there.
type Node = SetNode<RuleNumber>;

struct Search<'a> {
    smaller: &'a Ta,
    bigger: &'a Ta,
    finder: PostFinder<'a>,
    nodes: Vec<Node>,
    /// The nodes of the subtrees of each node.
    children: Slices<NodeNumber>,
    /// The nodes to be processed.
    stack: Vec<NodeNumber>,
    /// The nodes that have a set, for each state of the smaller automaton.
    antichains: Vec<Antichain>,
    /// The nodes that were taken from the stack, for each state of the smaller automaton.
    processed: Vec<Vec<NodeNumber>>,
    /// The nodes chosen for the first children of the next node.
    chosen: Vec<NodeNumber>,
    /// The positions among the processed nodes that are left to choose for the first children.
    choices: Vec<Range<usize>>,
}

impl<'a> Search<'a> {
    fn new(smaller: &'a Ta, bigger: &'a Ta) -> Search<'a> {
        Search {
            smaller,
            bigger,
            finder: PostFinder::new(bigger),
            nodes: Vec::new(),
            children: Slices::new(),
            stack: Vec::new(),
            antichains: vec![Antichain::default(); smaller.num_states()],
            processed: vec![Vec::new(); smaller.num_states()],
            chosen: Vec::new(),
            choices: Vec::new(),
        }
    }

    /// Visits nodes until one has a tree that only the smaller automaton accepts, and stops with this one.
    fn run(&mut self) -> ControlFlow<NodeNumber> {
        let rules = &self.smaller.rules;

        for rule in rules.numbers() {
            if rules.children(rule).is_empty() {
                self.visit(rule)?;
            }
        }

        let by_child = self.smaller.rules_by_child();
        let mut missing = MissingChildren::new(rules);
        let mut is_reached = vec![false; self.smaller.num_states()];

        while let Some(node) = self.stack.pop() {
            if self.is_covered(node) {
                continue;
            }

            let state = rules.target(self.nodes[node].data);
            let with_child = by_child.get(state.index());
            self.processed[state].push(node);

            if !mem::replace(&mut is_reached[state], true) {
                for &rule in with_child {
                    missing.reach(rule);
                }
            }

            for same in with_child.chunk_by(PartialEq::eq) {
                if !self.is_covered(node) && missing.has_none(same[0]) {
                    self.expand(node, same[0])?;
                }
            }
        }

        ControlFlow::Continue(())
    }

    fn is_covered(&self, node: NodeNumber) -> bool {
        self.nodes[node].set().is_none()
    }

    /// Visits the parents that `rule` gives to `node`, the last processed one, and to other processed nodes.
    fn expand(&mut self, node: NodeNumber, rule: RuleNumber) -> ControlFlow<NodeNumber> {
        let children = self.smaller.rules.children(rule);

        for &child in children {
            let nodes = &self.nodes;
            let processed = &mut self.processed[child];
            processed.retain(|&node| nodes[node].set().is_some());

            if processed.is_empty() {
                return ControlFlow::Continue(());
            }
        }

        let state = self.smaller.rules.target(self.nodes[node].data);

        for (position, _) in children
            .iter()
            .enumerate()
            .filter(|&(_, &child)| child == state)
        {
            self.choose(node, rule, position)?;
        }

        ControlFlow::Continue(())
    }

    /// Visits the parents for all choices of nodes for the children, where the child at `position` is the first one to
    /// get `node`. Stops early once another node covers `node`.
    fn choose(
        &mut self,
        node: NodeNumber,
        rule: RuleNumber,
        position: usize,
    ) -> ControlFlow<NodeNumber> {
        let children = self.smaller.rules.children(rule);

        let all_choices = |processed: &[Vec<NodeNumber>], index: usize| {
            let num_processed = processed[children[index]].len();

            match index.cmp(&position) {
                Ordering::Equal => num_processed - 1..num_processed,
                Ordering::Less if children[index] == children[position] => 0..num_processed - 1,
                _ => 0..num_processed,
            }
        };

        self.choices.clear();
        self.choices.push(all_choices(&self.processed, 0));

        while !self.is_covered(node)
            && let Some(choices) = self.choices.last_mut()
        {
            let Some(choice) = choices.next() else {
                self.choices.pop();
                continue;
            };

            let index = self.choices.len() - 1;
            let choice = self.processed[children[index]][choice];

            if self.is_covered(choice) {
                continue;
            }

            self.chosen.truncate(index);
            self.chosen.push(choice);

            if self.chosen.len() < children.len() {
                let choices = all_choices(&self.processed, self.chosen.len());
                self.choices.push(choices);
            } else if !self.chosen.iter().any(|&chosen| self.is_covered(chosen)) {
                self.visit(rule)?;
            }
        }

        ControlFlow::Continue(())
    }

    /// Adds the node for `rule` above the chosen nodes, unless another one covers it.
    fn visit(&mut self, rule: RuleNumber) -> ControlFlow<NodeNumber> {
        let nodes = &self.nodes;
        let children = self.chosen.iter().map(|&chosen| nodes[chosen].states());

        let Rule { label, target, .. } = self.smaller.rules.get(rule);
        let states = self.finder.targets(label, children);
        let macrostate = Macrostate::new(states);
        let antichain = &mut self.antichains[target];

        if antichain.covers(&self.nodes, macrostate) {
            return ControlFlow::Continue(());
        }

        let is_counterexample =
            self.smaller.finals.contains(&target) && !self.bigger.is_accepting(states);

        let node = NodeNumber::from(self.nodes.len());

        self.nodes.push(Node::new(macrostate, rule));
        self.children.push(self.chosen.iter().copied());

        if is_counterexample {
            return ControlFlow::Break(node);
        }

        antichain.insert(&mut self.nodes, macrostate, node.index());
        self.stack.push(node);

        ControlFlow::Continue(())
    }
}

impl Ta {
    /// Whether `other` accepts all trees that this automaton accepts.
    ///
    /// ```
    /// use mata_tree::{RankError, Rule, Ta, Tree};
    /// use mata_core::State;
    ///
    /// // All trees over f and a, and those with an even number of f.
    /// let [p, q] = [0, 1].map(State::from);
    /// let mut all = Ta::new();
    /// all.insert(Rule::leaf('a', p))?;
    /// all.insert(Rule::new('f', &[p], p))?;
    /// all.insert_final(p);
    ///
    /// let mut even = Ta::new();
    /// even.insert(Rule::leaf('a', p))?;
    /// even.insert(Rule::new('f', &[p], q))?;
    /// even.insert(Rule::new('f', &[q], p))?;
    /// even.insert_final(p);
    ///
    /// assert!(even.is_included_in(&all));
    /// assert_eq!(all.find_tree_not_in(&even), Some(Tree::new('f', [Tree::leaf('a')])));
    /// # Ok::<(), RankError>(())
    /// ```
    #[must_use]
    pub fn is_included_in(&self, other: &Ta) -> bool {
        Search::new(self, other).run().is_continue()
    }

    /// A tree that this automaton accepts and `other` does not, or `None` if there is no such tree.
    ///
    /// The tree can have exponentially more nodes than the automata have states, as equal parts of it are not shared.
    /// [`find_tree_not_in_within`](Ta::find_tree_not_in_within) takes a limit.
    #[must_use]
    pub fn find_tree_not_in(&self, other: &Ta) -> Option<Tree> {
        Limits::unlimited(|limits| self.find_tree_not_in_within(other, limits))
    }

    /// The tree that [`find_tree_not_in`](Ta::find_tree_not_in) gives, unless it has more nodes than `limits` allow.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the tree would have more nodes than `limits` allow. The language is not included then.
    pub fn find_tree_not_in_within(
        &self,
        other: &Ta,
        limits: &Limits,
    ) -> Result<Option<Tree>, LimitExceeded> {
        let mut search = Search::new(self, other);

        let ControlFlow::Break(root) = search.run() else {
            return Ok(None);
        };

        let node_of = |node: NodeNumber| {
            let symbol = self.rules.label(search.nodes[node].data);
            (symbol, search.children.get(node.index()))
        };

        Tree::unfold(root, node_of, limits).map(Some)
    }
}
