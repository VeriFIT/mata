//! Smaller automata by merging states, for the same language by simulations, or for a larger one by abstractions.
//!
//! A simulation starts with all pairs of states and loses those that break its condition, until none does. If a state
//! loses a pair, only the states whose condition looks at this state are checked again. The downward simulation
//! compares what is below two states in a tree, and the upward one what is around them. How the two are composed is
//! from Abdulla, Bouajjani, Holik, Kaati and Vojnar, "Computing Simulations over Tree Automata" (2008).
//!
//! The collapses by predicates and by height divide the states of a deterministic automaton into classes and merge each
//! class. They are the abstractions of abstract regular tree model checking.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::hash::{BuildHasher, Hash};
use std::iter;

use mata_core::nfa::Granularity;
use mata_core::simulation::{BinaryRelation, Relation};
use mata_core::{LimitExceeded, Limits, Renaming, State};
use mata_types::collections::slices::{Buckets, SliceTable};
use rustc_hash::FxBuildHasher;

use crate::product::common_runs;
use crate::rules::{RuleGroups, RuleList, RuleNumber, RuleTable, group_by_child, group_rules};
use crate::{Rule, Ta};

/// The rules of each state by a key, which is the same for a rule and one that simulates it.
#[derive(Clone, Debug)]
struct KeyedRules<K> {
    groups: RuleGroups<K>,
    /// The keys of each state as a set of bits, where several keys can share a bit. If a state has a bit that another
    /// one does not have, it has such a key too. This makes both simulations faster.
    key_sets: Vec<u64>,
}

impl<K: Ord + Hash> KeyedRules<K> {
    fn new(groups: RuleGroups<K>) -> KeyedRules<K> {
        let bit_of = |key| 1 << (FxBuildHasher.hash_one(key) % 64);
        let key_sets = groups
            .iter()
            .map(|groups| groups.keys().map(bit_of).fold(0, |set, bit| set | bit))
            .collect();

        KeyedRules { groups, key_sets }
    }

    /// Whether for each rule of `state`, `is_match` holds for one of `other` with the same key.
    fn are_matched(
        &self,
        state: State,
        other: State,
        is_match: impl Fn(&K, RuleNumber, RuleNumber) -> bool,
    ) -> bool {
        self.key_sets[state] & !self.key_sets[other] == 0
            && self.groups[state].iter().all(|(key, group)| {
                self.groups[other].get(key).is_some_and(|candidates| {
                    group.iter().all(|&rule| {
                        let mut candidates = candidates.iter();
                        candidates.any(|&candidate| is_match(key, rule, candidate))
                    })
                })
            })
    }
}

impl Ta {
    /// The greatest downward simulation, in which `q` is related to the states that simulate it.
    ///
    /// A state `r` simulates `q` if for every rule with the target `q` there is one with the same symbol and the target
    /// `r` whose children simulate those of the first one. Then every tree that can get `q` at its root can get `r`
    /// too.
    ///
    /// ```
    /// use mata_core::simulation::Relation;
    /// use mata_tree::{RankError, Rule, Ta};
    ///
    /// let mut automaton = Ta::new();
    /// automaton.insert(Rule::leaf('a', 0))?;
    /// automaton.insert(Rule::leaf('a', 1))?;
    /// automaton.insert(Rule::leaf('b', 1))?;
    ///
    /// let simulation = automaton.downward_simulation();
    /// assert!(simulation.get(0, 1));
    /// assert!(!simulation.get(1, 0));
    /// # Ok::<(), RankError>(())
    /// ```
    #[must_use]
    pub fn downward_simulation(&self) -> BinaryRelation {
        let rules = &self.rules;
        let by_target = rules
            .numbers()
            .map(|rule| (rules.target(rule), rules.label(rule), rule));

        let by_target = KeyedRules::new(group_rules(self.num_states(), by_target));
        let everything = BinaryRelation::new(self.num_states(), true);
        let parents = pairs(self, |rule, child| (child, rule.target));

        refine(everything, &parents, |relation, state, other| {
            by_target.are_matched(state, other, |_, rule, candidate| {
                let mut pairs = iter::zip(rules.children(rule), rules.children(candidate));
                pairs.all(|(child, other)| relation.get(child.index(), other.index()))
            })
        })
    }

    /// The greatest upward simulation with respect to the [downward one](Ta::downward_simulation).
    ///
    /// A state `r` simulates `q` if it is final when `q` is, and if for every rule with `q` as a child there is one
    /// with the same symbol and with `r` at the same place, whose target simulates that of the first one and whose
    /// other children simulate those of the first one downwards.
    #[must_use]
    pub fn upward_simulation(&self) -> BinaryRelation {
        self.upward_simulation_by(&self.downward_simulation())
    }

    /// Merges the states that simulate each other [downwards](Ta::downward_simulation) and removes those that are on no
    /// accepting run then.
    ///
    /// Returns the automaton with the new number of every state. The language stays the same.
    #[must_use]
    pub fn reduce_by_downward_simulation(&self) -> (Ta, Renaming) {
        self.merged(&self.downward_simulation())
    }

    /// Merges states by the downward and the upward simulation together and removes those that are on no accepting run
    /// then.
    ///
    /// Returns the automaton with the new number of every state. The language stays the same, which it would not with
    /// the upward simulation alone.
    #[must_use]
    pub fn reduce_by_composed_simulation(&self) -> (Ta, Renaming) {
        let num_states = self.num_states();
        let downward = self.downward_simulation();
        let upward = self.upward_simulation_by(&downward);

        // A state is related to another one if some state simulates it downwards and the other one upwards.
        let mut composed = BinaryRelation::new(num_states, false);

        for state in 0..num_states {
            for other in 0..num_states {
                let mut words = iter::zip(downward.row_words(state), upward.row_words(other));

                if words.any(|(simulators, other_simulators)| simulators & other_simulators != 0) {
                    composed.set(state, other, true);
                }
            }
        }

        // Only the pairs count that stay related when the second state is replaced by one that simulates it.
        let mut extensible = BinaryRelation::new(num_states, false);

        for state in 0..num_states {
            for other in composed.row(state) {
                let mut words = iter::zip(downward.row_words(other), composed.row_words(state));

                if words.all(|(simulators, related)| simulators & !related == 0) {
                    extensible.set(state, other, true);
                }
            }
        }

        self.merged(&extensible)
    }

    fn upward_simulation_by(&self, downward: &BinaryRelation) -> BinaryRelation {
        let rules = &self.rules;
        let by_child = group_by_child(self.num_states(), rules, |label| label);
        let by_child = KeyedRules::new(by_child);
        let mut by_finals = BinaryRelation::new(self.num_states(), true);

        for state in &self.finals {
            for other in self.states().filter(|other| !self.finals.contains(other)) {
                by_finals.set(state.index(), other.index(), false);
            }
        }

        let siblings = pairs(self, |rule, child| (rule.target, child));

        refine(by_finals, &siblings, |relation, state, other| {
            by_child.are_matched(state, other, |&(_, position), rule, candidate| {
                let [rule, candidate] = [rule, candidate].map(|number| rules.get(number));
                let mut pairs = iter::zip(rule.children, candidate.children).enumerate();

                relation.get(rule.target.index(), candidate.target.index())
                    && pairs.all(|(index, (child, other))| {
                        index == position || downward.get(child.index(), other.index())
                    })
            })
        })
    }

    /// The trimmed automaton in which the states are merged that `preorder` relates in both directions, with the new
    /// number of every state.
    fn merged(&self, preorder: &BinaryRelation) -> (Ta, Renaming) {
        let classes = preorder.symmetric_quotient_projection();
        let classes = Renaming::merging(self.num_states(), classes);
        let (merged, renaming) = self.quotient(&classes);
        let renaming = classes.then(&renaming);

        (merged, renaming.expect("there is a state for each class"))
    }

    /// The trimmed automaton with the states of each class merged into one, and the new number of every class.
    fn quotient(&self, classes: &Renaming) -> (Ta, Renaming) {
        let new_state = |state: &State| classes.class_of(*state);
        let by_target = self.rules_by_target();
        let mut rules = RuleList::new();
        let mut table = RuleTable::default();
        let mut children = Vec::new();

        for target in self.states() {
            for &rule in by_target.get(target.index()) {
                children.clear();
                children.extend(self.rules.children(rule).iter().map(new_state));

                let rule = Rule::new(self.rules.label(rule), &children, new_state(&target));
                table.insert(&mut rules, rule);
            }
        }

        let finals = self.finals.iter().map(new_state).collect();

        let mut quotient = Ta::from_parts(
            classes.num_new_states(),
            finals,
            rules,
            self.alphabet.clone(),
        );
        let renaming = quotient.trim();

        (quotient, renaming)
    }
}

impl Ta {
    /// Merges states that the given automata do not tell apart.
    ///
    /// The language of a state is the set of trees that can get it at their root. For each state, the method notes
    /// which states of `predicates` share a tree with it, or only which final ones for
    /// [`Languages`](Granularity::Languages). States with the same notes become one.
    ///
    /// The states are the useful ones of the deterministic automaton that [`determinize`](Ta::determinize) gives. The
    /// result accepts all trees that this automaton accepts and maybe more. For [`States`](Granularity::States), it has
    /// no tree in common with a predicate unless this automaton has one.
    ///
    /// # Panics
    ///
    /// If the deterministic automaton has more than [`MAX_STATES`](State::MAX_STATES) states.
    /// [`collapse_by_predicates_within`](Ta::collapse_by_predicates_within) returns an error instead.
    #[must_use]
    pub fn collapse_by_predicates<'a>(
        &self,
        predicates: impl IntoIterator<Item = &'a Ta>,
        granularity: Granularity,
    ) -> Ta {
        Limits::unlimited(|limits| {
            self.collapse_by_predicates_within(predicates, granularity, limits)
        })
    }

    /// The automaton that [`collapse_by_predicates`](Ta::collapse_by_predicates) gives, unless the deterministic one
    /// exceeds one of `limits`. It can have exponentially many states.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the deterministic automaton would have more states or rules than `limits` allow.
    pub fn collapse_by_predicates_within<'a>(
        &self,
        predicates: impl IntoIterator<Item = &'a Ta>,
        granularity: Granularity,
        limits: &Limits,
    ) -> Result<Ta, LimitExceeded> {
        // Useless states would keep sets of states apart that accept the same trees.
        let mut input = self.clone();
        input.trim();

        let dfa = input.to_trimmed_dfa(limits)?;
        let mut classes = Renaming::merging(1, dfa.states().map(|_| 0));

        for predicate in predicates {
            let mut partners = vec![Vec::new(); dfa.num_states()];
            let Ok(pairs) = common_runs(&dfa, predicate, |_, _, _| Ok::<_, Infallible>(()));

            for &(state, partner) in &pairs {
                if granularity == Granularity::States || predicate.finals.contains(&partner) {
                    partners[state].push(partner);
                }
            }

            for states in &mut partners {
                states.sort_unstable();
            }

            classes = classes.refined(|state| partners[state].iter().copied());
        }

        Ok(dfa.quotient(&classes).0)
    }

    /// Merges states that are children in similar rules. A larger `height` tells more states apart.
    ///
    /// The states are the useful ones of the deterministic automaton that [`determinize`](Ta::determinize) gives. At
    /// height 0, only final states are apart from the others. A further round splits the states of a class whose rules
    /// differ in the symbol, in the position of the state, or in the classes of the siblings and of the target.
    ///
    /// The result accepts all trees that this automaton accepts and maybe more, at any height.
    ///
    /// # Panics
    ///
    /// If the deterministic automaton has more than [`MAX_STATES`](State::MAX_STATES) states.
    /// [`collapse_by_height_within`](Ta::collapse_by_height_within) returns an error instead.
    #[must_use]
    pub fn collapse_by_height(&self, height: usize) -> Ta {
        Limits::unlimited(|limits| self.collapse_by_height_within(height, limits))
    }

    /// The automaton that [`collapse_by_height`](Ta::collapse_by_height) gives, unless the deterministic one exceeds one
    /// of `limits`. It can have exponentially many states.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the deterministic automaton would have more states or rules than `limits` allow.
    pub fn collapse_by_height_within(
        &self,
        height: usize,
        limits: &Limits,
    ) -> Result<Ta, LimitExceeded> {
        let dfa = self.to_trimmed_dfa(limits)?;
        let is_final = |state| usize::from(dfa.finals.contains(&state));
        let mut classes = Renaming::merging(2, dfa.states().map(is_final));

        for _ in 0..height {
            let refined = dfa.refined_by_parents(&classes);

            if refined == classes {
                break;
            }

            classes = refined;
        }

        Ok(dfa.quotient(&classes).0)
    }

    /// The deterministic automaton with the same language whose states are all on accepting runs.
    fn to_trimmed_dfa(&self, limits: &Limits) -> Result<Ta, LimitExceeded> {
        let mut dfa = self.determinize_within(limits)?;
        dfa.trim();

        Ok(dfa)
    }

    /// Splits the classes by the rules in which their states are children, with the classes of the other states.
    fn refined_by_parents(&self, classes: &Renaming) -> Renaming {
        let class_of = |state: &State| classes.class_of(*state).index();
        let mut table = SliceTable::new();
        // States are compared within a class only, so the own class may stand among those of the siblings.
        let mut contexts_of = vec![Vec::new(); self.num_states()];
        let mut classes_of_rule = Vec::new();

        for rule in self.rules() {
            classes_of_rule.clear();
            classes_of_rule.extend([rule.label.value() as usize, class_of(&rule.target)]);
            classes_of_rule.extend(rule.children.iter().map(class_of));

            let (number, _) = table.find_or_insert(&classes_of_rule);

            for (position, child) in rule.children.iter().enumerate() {
                contexts_of[*child].push((number, position));
            }
        }

        for contexts in &mut contexts_of {
            contexts.sort_unstable();
            contexts.dedup();
        }

        classes.refined(|state| {
            let contexts = contexts_of[state].iter();
            contexts.flat_map(|&(rule, position)| [rule, position].map(State::from_index))
        })
    }
}

/// The pairs of states that `pair_of` gives for each child of each rule, as the second states by the first ones.
fn pairs(automaton: &Ta, pair_of: impl Fn(&Rule<'_>, State) -> (State, State)) -> Buckets<State> {
    let pair_of = &pair_of;
    let pairs = automaton.rules().flat_map(|rule| {
        rule.children.iter().map(move |&child| {
            let (first, second) = pair_of(&rule, child);
            (first.index(), second)
        })
    });

    Buckets::from_items(automaton.num_states(), pairs)
}

/// Removes the pairs of a relation for which `is_kept` does not hold until it holds for all of them.
///
/// Whether it holds for a pair may depend only on the pairs whose first state has that of the pair in its bucket of
/// `dependents`, and it may not start to hold when the relation shrinks.
fn refine(
    mut relation: BinaryRelation,
    dependents: &Buckets<State>,
    is_kept: impl Fn(&BinaryRelation, State, State) -> bool,
) -> BinaryRelation {
    let mut queue = State::first(dependents.num_buckets()).collect::<VecDeque<_>>();
    let mut is_queued = vec![true; queue.len()];
    let mut related = Vec::new();

    while let Some(state) = queue.pop_front() {
        is_queued[state] = false;
        related.clear();
        related.extend(relation.row(state.index()));
        let mut is_changed = false;

        for &other in &related {
            if other != state.index() && !is_kept(&relation, state, State::from_index(other)) {
                relation.set(state.index(), other, false);
                is_changed = true;
            }
        }

        if !is_changed {
            continue;
        }

        for &dependent in dependents.get(state.index()) {
            if !is_queued[dependent] {
                is_queued[dependent] = true;
                queue.push_back(dependent);
            }
        }
    }

    relation
}
