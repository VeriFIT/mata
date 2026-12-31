//! The subset construction for tree automata.
//!
//! The states of the result are sets of states, called macrostates here, that the root of a tree can get.
//! [`Construction`] takes them in the order in which they are found. For each one, it chooses macrostates for the
//! children of the rules in all ways in which this one is the last one found, so every choice is made once.
//!
//! The children get their macrostates one after the other, and only the rules stay that match all of them so far. When
//! every child has one, the targets of these rules are a macrostate.

use std::mem;
use std::ops::Range;

use mata_core::delta::StateUnion;
use mata_core::nfa::Subsets;
use mata_core::{LimitExceeded, Limits, State, Symbol};
use mata_types::collections::slices::{SliceTable, Slices};

use crate::Ta;
use crate::automaton::leaf_targets;
use crate::rules::{MissingChildren, RuleList, RuleNumber, group_by_child};

/// If fewer than one of so many macrostates match a child, they are sorted. Otherwise, a look at all of them in their
/// order takes less time.
const MACROSTATES_PER_MATCH: usize = 16;

/// The sets of states that are the states of the result.
struct Macrostates {
    table: SliceTable<State>,
    /// The macrostates with each state, ascending.
    containing: Vec<Vec<State>>,
}

impl Macrostates {
    /// The state for the macrostate with the given sorted states, a new one if there is none.
    fn state_of(&mut self, states: &[State]) -> State {
        let (index, is_new) = self.table.find_or_insert(states);
        let macrostate = State::from_index(index);

        if is_new {
            for state in states {
                self.containing[*state].push(macrostate);
            }
        }

        macrostate
    }
}

/// A symbol with a macrostate for one of its children. The children before it get only smaller macrostates and those
/// after it no larger ones, so that every choice of macrostates is made once.
#[derive(Clone, Copy)]
struct Fixed {
    symbol: Symbol,
    rank: usize,
    position: usize,
    macrostate: State,
}

/// The choices for one child that are left.
struct Choices {
    /// Where the candidates for this child start. They go on to those for the next child.
    start: usize,
    /// Where those that are left start.
    next: usize,
}

struct Construction<'a> {
    automaton: &'a Ta,
    limits: &'a Limits,
    macrostates: Macrostates,
    /// The chosen macrostates.
    children: Vec<State>,
    /// The macrostates that the children can get, ascending for each child, with the rules that match them and all that
    /// was chosen for the children before.
    candidates: Vec<(State, RuleNumber)>,
    /// The children with candidates in the order in which they get macrostates.
    choices: Vec<Choices>,
    /// The rules that match each macrostate for the child whose choices come next. They are empty in between.
    matching: Vec<Vec<RuleNumber>>,
    /// The macrostates with such rules.
    matched: Vec<State>,
    union: StateUnion,
    result: RuleList<Symbol>,
}

impl<'a> Construction<'a> {
    fn new(automaton: &'a Ta, limits: &'a Limits) -> Construction<'a> {
        Construction {
            automaton,
            limits,
            macrostates: Macrostates {
                table: SliceTable::new(),
                containing: vec![Vec::new(); automaton.num_states()],
            },
            children: Vec::new(),
            candidates: Vec::new(),
            choices: Vec::new(),
            matching: Vec::new(),
            matched: Vec::new(),
            union: StateUnion::new(),
            result: RuleList::new(),
        }
    }

    /// The rules of the result and the macrostates that its states stand for.
    fn run(mut self) -> Result<(RuleList<Symbol>, Slices<State>), LimitExceeded> {
        for (symbol, targets) in leaf_targets(self.automaton) {
            let target = self.macrostates.state_of(&targets);
            self.result.push(symbol, [], target);
        }

        self.check_size()?;

        let rules = &self.automaton.rules;
        let by_child = group_by_child(self.automaton.num_states(), rules, |symbol| symbol);
        let mut missing = MissingChildren::new(rules);
        let mut is_reached = vec![false; self.automaton.num_states()];
        let mut groups = Vec::new();
        let mut num_done = 0;

        while num_done < self.macrostates.table.num_slices() {
            let macrostate = State::from_index(num_done);
            let states = self.macrostates.table.get(num_done);

            for &state in states {
                if !mem::replace(&mut is_reached[state], true) {
                    for &rule in by_child[state].values().flatten() {
                        missing.reach(rule);
                    }
                }
            }

            groups.clear();
            groups.extend(states.iter().flat_map(|&state| &by_child[state]));
            groups.sort_by_key(|&(key, _)| key);

            self.matching.push(Vec::new());

            for groups in groups.chunk_by(|(key, _), (next, _)| key == next) {
                let &(symbol, position) = groups[0].0;
                let rules = groups.iter().flat_map(|&(_, rules)| rules);

                // No choice of macrostates matches a rule with a child that has none.
                self.matching[num_done].extend(rules.filter(|&&rule| missing.has_none(rule)));

                if let Some(&rule) = self.matching[num_done].first() {
                    self.matched.push(macrostate);

                    self.choose(Fixed {
                        symbol,
                        rank: self.automaton.rules.children(rule).len(),
                        position,
                        macrostate,
                    })?;
                }
            }

            num_done += 1;
        }

        Ok((self.result, self.macrostates.table.into_slices()))
    }

    fn check_size(&self) -> Result<(), LimitExceeded> {
        self.limits
            .check_size(self.macrostates.table.num_slices(), self.result.len())
    }

    /// Adds the rules for all choices of macrostates for the other children. Only the fixed macrostate has matching
    /// rules.
    fn choose(&mut self, fixed: Fixed) -> Result<(), LimitExceeded> {
        self.children.resize(fixed.rank, fixed.macrostate);
        self.children[fixed.position] = fixed.macrostate;
        self.take_matching(fixed, fixed.position)?;

        while let Some(choices) = self.choices.last_mut() {
            let left = &self.candidates[choices.next..];

            let Some(&(macrostate, _)) = left.first() else {
                self.candidates.truncate(choices.start);
                self.choices.pop();

                continue;
            };

            let num_matching = left
                .iter()
                .take_while(|&&(other, _)| other == macrostate)
                .count();

            let chosen = choices.next..choices.next + num_matching;
            choices.next = chosen.end;

            // The fixed child comes first and the others in their order.
            let num_others = self.choices.len() - 1;
            let position_of = |other: usize| other + usize::from(other >= fixed.position);

            if let Some(last) = num_others.checked_sub(1) {
                self.children[position_of(last)] = macrostate;
            }

            self.match_child(fixed, position_of(num_others), chosen);
            self.take_matching(fixed, position_of(num_others))?;
        }

        Ok(())
    }

    /// Finds the rules among the given candidates that match each macrostate for the child at `position`.
    fn match_child(&mut self, fixed: Fixed, position: usize, chosen: Range<usize>) {
        let num_macrostates = fixed.macrostate.index() + usize::from(position > fixed.position);
        let matching = &mut self.matching[..num_macrostates];

        for &(_, rule) in &self.candidates[chosen] {
            let child = self.automaton.rules.children(rule)[position];

            for &macrostate in &self.macrostates.containing[child] {
                let Some(rules) = matching.get_mut(macrostate.index()) else {
                    break;
                };

                if rules.is_empty() {
                    self.matched.push(macrostate);
                }

                rules.push(rule);
            }
        }

        if self.matched.len() < num_macrostates / MACROSTATES_PER_MATCH {
            self.matched.sort_unstable();
        } else {
            let all = matching.iter().enumerate();
            let matched = all.filter(|(_, rules)| !rules.is_empty());

            self.matched.clear();
            self.matched
                .extend(matched.map(|(index, _)| State::from_index(index)));
        }
    }

    /// Makes the matching rules the candidates for the child at `position`. If it is the last one to get a macrostate,
    /// they become rules of the result at once.
    fn take_matching(&mut self, fixed: Fixed, position: usize) -> Result<(), LimitExceeded> {
        let is_last = self.choices.len() + 1 == fixed.rank;
        let start = self.candidates.len();

        for macrostate in self.matched.drain(..) {
            let rules = &mut self.matching[macrostate];

            if is_last {
                let targets = rules.iter().map(|&rule| self.automaton.rules.target(rule));
                let target = self.macrostates.state_of(self.union.collect(targets));

                self.children[position] = macrostate;
                self.result
                    .push(fixed.symbol, self.children.iter().copied(), target);
            } else {
                let candidates = rules.iter().map(|&rule| (macrostate, rule));
                self.candidates.extend(candidates);
            }

            rules.clear();
        }

        if !is_last {
            self.choices.push(Choices { start, next: start });
        }

        self.check_size()
    }
}

impl Ta {
    /// The deterministic automaton with the same language.
    ///
    /// Its states stand for the sets of states that a tree can get at its root. A tree that no run gets through has no
    /// state in the result either.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize(&self) -> Ta {
        self.determinize_with_subsets().0
    }

    /// The automaton that [`determinize`](Ta::determinize) gives, unless it exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or rules than `limits` allow.
    pub fn determinize_within(&self, limits: &Limits) -> Result<Ta, LimitExceeded> {
        self.determinize_limited(limits).map(|(dfa, _)| dfa)
    }

    /// The automaton that [`determinize`](Ta::determinize) gives, and the set of states of this automaton that each of
    /// its states stands for.
    ///
    /// ```
    /// use mata_tree::{RankError, Rule, Ta};
    /// use mata_core::State;
    ///
    /// let [p, q] = [0, 1].map(State::from);
    /// let mut automaton = Ta::new();
    /// automaton.insert(Rule::leaf('a', p))?;
    /// automaton.insert(Rule::leaf('a', q))?;
    /// automaton.insert(Rule::new('f', &[p], q))?;
    ///
    /// let (dfa, subsets) = automaton.determinize_with_subsets();
    /// assert!(dfa.is_deterministic());
    /// assert_eq!(subsets.iter().collect::<Vec<_>>(), [&[p, q][..], &[q]]);
    /// # Ok::<(), RankError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize_with_subsets(&self) -> (Ta, Subsets) {
        Limits::unlimited(|limits| self.determinize_limited(limits))
    }

    fn determinize_limited(&self, limits: &Limits) -> Result<(Ta, Subsets), LimitExceeded> {
        let (rules, macrostates) = Construction::new(self, limits).run()?;
        let finals = State::first(macrostates.num_slices())
            .zip(macrostates.iter())
            .filter(|(_, states)| self.is_accepting(states))
            .map(|(macrostate, _)| macrostate)
            .collect();

        let dfa = Ta::from_parts(
            macrostates.num_slices(),
            finals,
            rules,
            self.alphabet().clone(),
        );

        Ok((dfa, macrostates.into()))
    }
}
