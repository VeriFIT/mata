//! The simulation of only the pairs of states that a quotient reads.
//!
//! These are the pairs of states that may simulate each other, and those of two targets of the same post. A fast test
//! rules out most of them. The simulation is then the greatest fixpoint on the others and on the pairs that these
//! depend on. There are few of them unless many states are similar.

mod bounds;

use std::hash::Hash;
use std::iter;

use indexmap::IndexMap;
use indexmap::map::Entry;
use mata_types::collections::bits;
use mata_types::collections::slices::Buckets;
use mata_types::{Distances, LimitReached, Renaming, State, number};
use rustc_hash::{FxBuildHasher, FxHashMap};

use self::bounds::{Bounds, Groups, WidePost};
use crate::Lts;

/// The most tested pairs of states, targets and labels, for every state and transition. With more of them, a refinement
/// of all states is faster. Most systems need fewer than 100.
const MAX_WORK_PER_ELEMENT: u64 = 200;

/// The most work before weights tell more states apart. They take less time than this and often save most of a long
/// search, which then starts again.
const MAX_FIRST_WORK_PER_ELEMENT: u64 = 32;

/// The most pairs in groups of similar states, for every state and transition, before weights and formulas tell more
/// states apart, and the most after that. With more of them, a refinement of all states is faster.
const MAX_GROUPED_PER_ELEMENT: u64 = 3;
const MAX_GROUPED_WITH_WEIGHTS_PER_ELEMENT: u64 = 2;

/// The most rounds of growing formulas in a row that tell few more states apart. The formulas of the first round reach
/// a single final state only from the states near it.
const MAX_IDLE_ROUNDS: usize = 2;

/// The bound of the work for large systems, which keeps the numbers of all items within 32 bits.
const MAX_WORK: u64 = 1 << 31;

/// A new pair counts as this many tests, which bounds the memory.
const WORK_PER_PAIR: u64 = 4;

/// The most pairs of targets of the same post, for every state and transition. The posts of a dense system have the
/// same few pairs again and again. A pair is new only once and then takes little work, but it is looked up every time.
const MAX_TARGET_PAIRS_PER_ELEMENT: u64 = 3;

/// Posts with fewer targets are read target by target.
const MIN_WIDE: usize = 64;

/// What a quotient reads of a simulation.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct PairRelation {
    classes: Renaming,
    /// The classes that simulate each class, as far as the two have targets in the same post.
    simulators: Buckets<State>,
}

impl PairRelation {
    /// The classes of the states that simulate each other.
    #[must_use]
    pub fn classes(&self) -> &Renaming {
        &self.classes
    }

    /// The other classes that simulate `class`, without some that have no targets in a post with one of `class`.
    #[inline]
    #[must_use]
    pub fn simulators(&self, class: State) -> &[State] {
        self.simulators.get(class.index())
    }

    #[must_use]
    pub fn into_classes(self) -> Renaming {
        self.classes
    }
}

number! {
    /// The number of a pair.
    PairNumber
}

number! {
    /// The number of a requirement.
    RequirementNumber
}

number! {
    /// The number of an item of a list of requirements.
    DependentNumber
}

/// What is known about a pair of states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// Nothing speaks against the simulation so far.
    Open,
    /// The pair is not decided, since every pair that depends on it is refuted.
    Skipped,
    /// The second state does not simulate the first one.
    Refuted,
}

/// What the search knows about two different states, where the second one may simulate the first one. It does if one of
/// the choices of every requirement of the pair is not refuted.
#[derive(Clone, Debug)]
struct Pair {
    verdict: Verdict,
    /// Whether the quotient reads the pair.
    is_root: bool,
    /// The requirements that the pair is a choice of.
    first_dependent: Option<DependentNumber>,
}

/// A transition of the first state of `pair`. The second one needs a transition with the same label to a state that
/// simulates the target, and the pairs of these two are the choices.
#[derive(Clone, Debug)]
struct Requirement {
    pair: PairNumber,
    /// The choices that are not refuted.
    num_choices: u32,
}

/// An item of the list of requirements of a pair.
#[derive(Clone, Debug)]
struct Dependent {
    requirement: RequirementNumber,
    next: Option<DependentNumber>,
}

/// The work that is left until a refinement of all states is expected to be faster.
struct Work(u64);

impl Work {
    #[inline]
    fn spend(&mut self, work: u64) -> Result<(), LimitReached> {
        self.0 = self.0.checked_sub(work).ok_or(LimitReached)?;
        Ok(())
    }
}

/// The choices for the requirements of a pair before they get numbers.
#[derive(Default)]
struct Choices {
    /// The target of the first state for each requirement, and the number of its choices.
    targets: Vec<(State, usize)>,
    /// The targets of the second state that may simulate them.
    simulating: Vec<State>,
}

/// The search for the pairs of the simulation among those that pass the test of the bounds. It takes the greatest
/// fixpoint on the pairs that a quotient reads and those that they depend on.
struct Search<'a, K> {
    lts: &'a Lts,
    bounds: &'a Bounds<'a, K>,
    groups: &'a Groups,
    work: Work,
    /// The pairs of a simulated and a simulating state, by their numbers.
    pairs: IndexMap<(State, State), Pair, FxBuildHasher>,
    /// The pairs whose requirements are not known yet. The last one is the next.
    stack: Vec<PairNumber>,
    requirements: Vec<Requirement>,
    dependents: Vec<Dependent>,
    /// The refuted pairs whose dependents do not know it yet.
    refuted: Vec<PairNumber>,
    /// The wide posts that were read, by their numbers.
    wide_posts: FxHashMap<usize, WidePost>,
    /// The positions of targets in a wide post.
    positions: Vec<u64>,
}

impl<'a, K: PartialOrd + Hash> Search<'a, K> {
    /// A search that gives up after `max_work`.
    fn new(
        lts: &'a Lts,
        bounds: &'a Bounds<'a, K>,
        groups: &'a Groups,
        max_work: u64,
    ) -> Search<'a, K> {
        Search {
            lts,
            bounds,
            groups,
            work: Work(max_work.min(MAX_WORK)),
            pairs: IndexMap::default(),
            stack: Vec::new(),
            requirements: Vec::new(),
            dependents: Vec::new(),
            refuted: Vec::new(),
            wide_posts: FxHashMap::default(),
            positions: Vec::new(),
        }
    }

    /// The part of the simulation that a quotient reads.
    fn run(mut self) -> Result<PairRelation, LimitReached> {
        self.add_roots()?;

        // Depth-first, since a few pairs refute most others, and what else these led to is then not needed.
        let mut choices = Choices::default();

        while let Some(number) = self.stack.pop() {
            if self.is_needed(number)? {
                self.expand(number, &mut choices)?;
            } else {
                self.pairs[number.index()].verdict = Verdict::Skipped;
            }
        }

        Ok(self.relation())
    }

    /// Adds the pairs that a quotient reads.
    fn add_roots(&mut self) -> Result<(), LimitReached> {
        self.work.spend(self.groups.num_pairs())?;

        for group in self.groups.iter() {
            for simulated in group.clone() {
                for simulating in group.clone() {
                    if simulated != simulating && self.bounds.may_simulate(simulating, simulated) {
                        self.add_root(simulated, simulating)?;
                    }
                }
            }
        }

        let mut simulating = Vec::new();
        let mut target_pairs = Work(MAX_TARGET_PAIRS_PER_ELEMENT * self.lts.num_elements());

        for post in 0..self.lts.num_posts() {
            let targets = self.lts.post(post).targets;

            if targets.len() == 1 {
                continue;
            }

            for &simulated in targets {
                simulating.clear();
                self.collect_simulating(simulated, post, &mut simulating)?;
                target_pairs.spend(simulating.len() as u64)?;

                for &simulating in &simulating {
                    self.add_root(simulated, simulating)?;
                }
            }
        }

        Ok(())
    }

    fn add_root(&mut self, simulated: State, simulating: State) -> Result<(), LimitReached> {
        let number = self.number_of(simulated, simulating)?;
        self.pairs[number.index()].is_root = true;

        Ok(())
    }

    /// The number of a pair, which waits for its requirements if it is new.
    #[inline]
    fn number_of(
        &mut self,
        simulated: State,
        simulating: State,
    ) -> Result<PairNumber, LimitReached> {
        let entry = self.pairs.entry((simulated, simulating));
        let number = PairNumber::from(entry.index());

        if let Entry::Vacant(entry) = entry {
            entry.insert(Pair {
                verdict: Verdict::Open,
                is_root: false,
                first_dependent: None,
            });
            self.stack.push(number);
            self.work.spend(WORK_PER_PAIR)?;
        }

        Ok(number)
    }

    /// Whether the quotient reads the pair or an open pair depends on it.
    fn is_needed(&mut self, number: PairNumber) -> Result<bool, LimitReached> {
        let pair = &self.pairs[number.index()];

        if pair.is_root {
            return Ok(true);
        }

        for requirement in requirements_from(&self.dependents, pair.first_dependent) {
            self.work.spend(1)?;

            if self.pairs[self.requirements[requirement].pair.index()].verdict != Verdict::Refuted {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Adds the requirements of the pair and their choices, or refutes the pair.
    fn expand(&mut self, number: PairNumber, choices: &mut Choices) -> Result<(), LimitReached> {
        // The choices get numbers only after every requirement is known to have some.
        if !self.has_choices(number, choices)? {
            self.refute(number);
            return Ok(());
        }

        let mut simulating = choices.simulating.iter();

        for &(target, num_choices) in &choices.targets {
            let requirement = RequirementNumber::from(self.requirements.len());
            self.requirements.push(Requirement {
                pair: number,
                num_choices: 0,
            });

            for &simulating in simulating.by_ref().take(num_choices) {
                self.add_choice(requirement, target, simulating)?;
            }

            if self.requirements[requirement].num_choices == 0 {
                self.refute(number);
                return Ok(());
            }
        }

        Ok(())
    }

    /// Whether every transition of the first state of the pair has a choice. Collects those of the transitions whose
    /// target is not a target of the second state, too.
    fn has_choices(
        &mut self,
        number: PairNumber,
        choices: &mut Choices,
    ) -> Result<bool, LimitReached> {
        choices.targets.clear();
        choices.simulating.clear();

        let (simulated, simulating) = self.pairs.keys()[number.index()];
        let mut answers = self.lts.posts_of(simulating).peekable();

        for post in self.lts.posts(simulated) {
            self.work.spend(1)?;

            while answers
                .next_if(|&answer| self.lts.post(answer).label < post.label)
                .is_some()
            {
                self.work.spend(1)?;
            }

            let Some(answer) = answers.next_if(|&answer| self.lts.post(answer).label == post.label)
            else {
                return Ok(false);
            };

            for &target in post.targets {
                self.work.spend(1)?;

                if self.lts.post(answer).targets.binary_search(&target).is_ok() {
                    continue;
                }

                let num_before = choices.simulating.len();
                self.collect_simulating(target, answer, &mut choices.simulating)?;
                let num_choices = choices.simulating.len() - num_before;

                if num_choices == 0 {
                    return Ok(false);
                }

                choices.targets.push((target, num_choices));
            }
        }

        Ok(true)
    }

    /// Adds a choice to the requirement unless it is refuted.
    fn add_choice(
        &mut self,
        requirement: RequirementNumber,
        simulated: State,
        simulating: State,
    ) -> Result<(), LimitReached> {
        let number = self.number_of(simulated, simulating)?;
        let pair = &mut self.pairs[number.index()];

        if pair.verdict == Verdict::Refuted {
            return Ok(());
        }

        if pair.verdict == Verdict::Skipped {
            pair.verdict = Verdict::Open;
            self.stack.push(number);
        }

        self.requirements[requirement].num_choices += 1;

        self.dependents.push(Dependent {
            requirement,
            next: pair.first_dependent,
        });
        pair.first_dependent = Some(DependentNumber::from(self.dependents.len() - 1));

        Ok(())
    }

    /// Refutes the pair, and every other one that loses the last choice of a requirement by this.
    fn refute(&mut self, number: PairNumber) {
        self.pairs[number.index()].verdict = Verdict::Refuted;
        self.refuted.push(number);

        while let Some(number) = self.refuted.pop() {
            let first_dependent = self.pairs[number.index()].first_dependent;

            for requirement in requirements_from(&self.dependents, first_dependent) {
                let requirement = &mut self.requirements[requirement];
                requirement.num_choices -= 1;

                if requirement.num_choices > 0 {
                    continue;
                }

                let pair = &mut self.pairs[requirement.pair.index()];

                if pair.verdict != Verdict::Refuted {
                    pair.verdict = Verdict::Refuted;
                    self.refuted.push(requirement.pair);
                }
            }
        }
    }

    /// Appends the targets of a post that may simulate `simulated` and are another state.
    fn collect_simulating(
        &mut self,
        simulated: State,
        post: usize,
        simulating: &mut Vec<State>,
    ) -> Result<(), LimitReached> {
        let targets = self.lts.post(post).targets;
        let may_simulate =
            |&target: &State| target != simulated && self.bounds.may_simulate(target, simulated);

        if targets.len() < MIN_WIDE {
            self.work.spend(targets.len() as u64)?;
            simulating.extend(targets.iter().copied().filter(may_simulate));

            return Ok(());
        }

        let wide_post = self
            .wide_posts
            .entry(post)
            .or_insert_with(|| WidePost::new(targets, self.bounds));

        // About eight words take as long as one test.
        let num_words = wide_post.find(self.bounds.fingerprint(simulated), &mut self.positions);
        self.work.spend(num_words as u64 / 8 + 1)?;

        for position in bits::ones_of_row(&self.positions) {
            self.work.spend(1)?;
            simulating.extend(Some(targets[position]).filter(may_simulate));
        }

        Ok(())
    }

    /// Whether the pair was added and is not refuted.
    fn is_simulated(&self, simulated: State, simulating: State) -> bool {
        self.pairs
            .get(&(simulated, simulating))
            .is_some_and(|pair| pair.verdict != Verdict::Refuted)
    }

    /// What the quotient reads, after all pairs for it are decided.
    fn relation(&self) -> PairRelation {
        let num_states = self.lts.num_states();
        let mut least_equivalent = (0..num_states).collect::<Vec<_>>();
        let mut representatives = Vec::new();

        for group in self.groups.iter() {
            representatives.clear();

            for state in group {
                let representative = representatives.iter().find(|&&other| {
                    self.is_simulated(state, other) && self.is_simulated(other, state)
                });

                if let Some(representative) = representative {
                    least_equivalent[state] = representative.index();
                } else {
                    representatives.push(state);
                }
            }
        }

        let classes = Renaming::merging(num_states, least_equivalent);
        let class_of = |state| classes.class_of(state);

        let mut related = self
            .pairs
            .iter()
            .filter(|(_, pair)| pair.verdict == Verdict::Open)
            .map(|(&(simulated, simulating), _)| (class_of(simulated), class_of(simulating)))
            .filter(|(simulated, simulating)| simulated != simulating)
            .collect::<Vec<_>>();

        related.sort_unstable();
        related.dedup();

        let simulators = related
            .iter()
            .map(|&(simulated, simulating)| (simulated.index(), simulating));

        let simulators = Buckets::from_items(classes.num_new_states(), simulators);

        PairRelation {
            classes,
            simulators,
        }
    }
}

impl Lts {
    /// The part of the [`simulation`](Lts::simulation) with these keys that a quotient reads, or `None` if this is
    /// expected to take longer than the whole simulation.
    ///
    /// Each state has its key in `keys` and the length of its shortest word to one of `finals` in `lengths`. A state
    /// whose key is not smaller than that of a state of `finals` is in `finals`, too.
    #[doc(hidden)]
    pub fn pair_simulation<K: PartialOrd + Hash>(
        &self,
        keys: &[K],
        finals: &[State],
        lengths: &Distances,
    ) -> Option<PairRelation> {
        let num_elements = self.num_elements();
        let mut bounds = Bounds::new(self, finals, keys, lengths);
        let mut groups = Groups::new(self, &bounds);

        if groups.num_pairs() <= MAX_GROUPED_PER_ELEMENT * num_elements {
            let max_work = MAX_FIRST_WORK_PER_ELEMENT * num_elements;

            if let Ok(relation) = Search::new(self, &bounds, &groups, max_work).run() {
                return Some(relation);
            }
        }

        bounds.add_weights();
        groups = Groups::new(self, &bounds);

        let max_grouped = MAX_GROUPED_WITH_WEIGHTS_PER_ELEMENT * num_elements;

        // States with the same part of the bits are probably similar. With one label, the bits tell only how long the
        // words are.
        if groups.num_pairs() > max_grouped && self.num_labels() > 1 && !bounds.is_full() {
            return None;
        }

        let mut num_idle_rounds = 0;

        while groups.num_pairs() > max_grouped {
            if num_idle_rounds == MAX_IDLE_ROUNDS {
                return None;
            }

            let num_grouped = groups.num_pairs();
            bounds.grow_formulas();
            groups = Groups::new(self, &bounds);

            let is_idle = groups.num_pairs() > num_grouped / 4 * 3;
            num_idle_rounds = if is_idle { num_idle_rounds + 1 } else { 0 };
        }

        let max_work = MAX_WORK_PER_ELEMENT * num_elements;

        Search::new(self, &bounds, &groups, max_work).run().ok()
    }
}

/// The requirements in the list that starts with `first`.
fn requirements_from(
    dependents: &[Dependent],
    first: Option<DependentNumber>,
) -> impl Iterator<Item = RequirementNumber> {
    iter::successors(first, |&number| dependents[number].next)
        .map(|number| dependents[number].requirement)
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;
    use std::collections::VecDeque;

    use mata_types::ids::Distance;
    use mata_types::{SparseSet, Symbol};
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::Relation;

    /// A key that is comparable only with those on the same level.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    struct Key {
        level: usize,
        is_final: bool,
    }

    impl PartialOrd for Key {
        fn partial_cmp(&self, other: &Key) -> Option<Ordering> {
            (self.level == other.level).then(|| self.is_final.cmp(&other.is_final))
        }
    }

    /// A system with final states.
    #[derive(Default)]
    struct System {
        num_states: usize,
        transitions: Vec<(State, Symbol, State)>,
        finals: SparseSet,
    }

    impl System {
        fn with_states(num_states: usize) -> System {
            System {
                num_states,
                ..System::default()
            }
        }

        fn add_state(&mut self) -> State {
            self.num_states += 1;
            State::from_index(self.num_states - 1)
        }

        fn insert(&mut self, source: State, symbol: Symbol, target: State) {
            self.num_states = self.num_states.max(source.max(target).index() + 1);
            self.transitions.push((source, symbol, target));
        }

        fn states(&self) -> impl Iterator<Item = State> + use<> {
            State::first(self.num_states)
        }

        fn first_target(&self, source: State, symbol: Symbol) -> State {
            let transitions = self.transitions.iter();
            let targets = transitions
                .filter(|&&(from, label, _)| (from, label) == (source, symbol))
                .map(|&(_, _, target)| target);

            targets.min().expect("the state has the symbol")
        }

        fn lts(&self) -> Lts {
            Lts::new(self.num_states, self.transitions.iter().copied())
        }

        /// The length of the shortest path from each state to a final one.
        fn distances_to_final(&self, lts: &Lts) -> Distances {
            let sources = lts.sources();
            let mut lengths = vec![Distance::NO_PATH; self.num_states];
            let mut queue = VecDeque::from(self.finals.to_vec());

            for &state in &self.finals {
                lengths[state] = Distance::ZERO;
            }

            while let Some(state) = queue.pop_front() {
                for &source in sources.get(state.index()) {
                    if lengths[source].get().is_none() {
                        lengths[source] = lengths[state].next();
                        queue.push_back(source);
                    }
                }
            }

            Distances::new(lengths)
        }
    }

    /// Compares the simulation of pairs with the one of all states. Returns whether there was not too much work.
    fn check(system: &System, level_of: impl Fn(State) -> usize) -> bool {
        let key_of = |state| Key {
            level: level_of(state),
            is_final: system.finals.contains(state),
        };

        let lts = system.lts();
        let keys = system.states().map(key_of).collect::<Vec<_>>();
        let lengths = system.distances_to_final(&lts);

        let Some(relation) = lts.pair_simulation(&keys, &system.finals, &lengths) else {
            return false;
        };

        let expected = lts.block_simulation(key_of);
        let least_equivalent = expected.symmetric_quotient_projection();
        let classes = Renaming::merging(expected.num_elements(), least_equivalent);
        assert_eq!(*relation.classes(), classes);

        let class_of = |state| classes.class_of(state);

        for post in 0..lts.num_posts() {
            let targets = lts.post(post).targets;

            for &p in targets {
                for &q in targets {
                    let is_listed = relation.simulators(class_of(p)).contains(&class_of(q));
                    let is_expected =
                        class_of(p) != class_of(q) && expected.get(p.index(), q.index());
                    assert_eq!(is_listed, is_expected);
                }
            }
        }

        true
    }

    fn random_state(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> State {
        State::from_index(rng.random_range(0..num_states))
    }

    fn random_symbol(rng: &mut Xoshiro256PlusPlus, num_symbols: u32) -> Symbol {
        Symbol::new(rng.random_range(0..num_symbols))
    }

    fn random_system(
        rng: &mut Xoshiro256PlusPlus,
        num_states: usize,
        num_symbols: u32,
        num_transitions: usize,
    ) -> System {
        let mut system = System::with_states(num_states);

        for _ in 0..num_transitions {
            let symbol = random_symbol(rng, num_symbols);
            let [source, target] = [(); 2].map(|()| random_state(rng, num_states));
            system.insert(source, symbol, target);
        }

        system.finals = system.states().filter(|_| rng.random_bool(0.2)).collect();

        system
    }

    fn small_system(seed: u64) -> System {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_states = rng.random_range(1..40);
        let num_symbols = rng.random_range(1..5);
        let num_transitions = rng.random_range(0..4 * num_states);

        random_system(&mut rng, num_states, num_symbols, num_transitions)
    }

    #[test]
    fn small_systems() {
        let mut num_checked = 0;

        for seed in 0..3000 {
            let num_levels = if seed % 2 == 0 { 1 } else { 2 };
            let is_checked = check(&small_system(seed), |state| state.index() % num_levels);
            num_checked += u32::from(is_checked);
        }

        assert!(num_checked > 2000);
    }

    /// No test may rule out a pair of the simulation.
    #[test]
    fn tests_of_similar_states() {
        for seed in 0..1000 {
            let system = small_system(seed);
            let lts = system.lts();
            let is_final = |state| system.finals.contains(state);
            let keys = system.states().map(is_final).collect::<Vec<_>>();
            let lengths = system.distances_to_final(&lts);
            let expected = lts.block_simulation(is_final);

            let mut bounds = Bounds::new(&lts, &system.finals, &keys, &lengths);
            bounds.add_weights();

            for _ in 0..4 {
                for p in system.states() {
                    for q in system.states() {
                        if expected.get(p.index(), q.index()) {
                            assert!(bounds.may_simulate(q, p));
                        }
                    }
                }

                bounds.grow_formulas();
            }
        }
    }

    /// A cycle through all states, which are on one level.
    fn cycle(num_states: usize) -> System {
        let mut system = System::with_states(num_states);

        for state in system.states() {
            let next = State::from_index((state.index() + 1) % num_states);
            system.insert(state, Symbol::new(0), next);
        }

        system
    }

    /// Only the distance to the final state tells the states apart.
    #[test]
    fn cycle_with_a_final_state() {
        let mut system = cycle(3000);
        system.finals.insert(0);
        assert!(check(&system, |_| 0));
    }

    /// Many states have equally long shortest words, but no two are equally far from the only other symbol.
    #[test]
    fn cycle_with_a_rare_symbol() {
        let mut system = cycle(3000);
        system.finals = system.states().step_by(10).collect();
        system.insert(State::from(0), Symbol::new(1), State::from(1));

        // The second target simulates the first one, and only it has the rare symbol.
        let [source, simulated, simulating] = [0, 1, 2].map(|_| system.add_state());
        system.insert(simulating, Symbol::new(1), State::from(0));

        for target in [simulated, simulating] {
            system.insert(source, Symbol::new(0), target);
            system.insert(target, Symbol::new(0), State::from(0));
        }

        assert!(check(&system, |_| 0));
    }

    /// One of two targets is closer to the rare symbol and the other one is closer to the final state. The steps to
    /// this state have to be compared one by one unless the ways to the symbol are.
    #[test]
    fn cycle_with_long_common_ways() {
        const NUM_STATES: usize = 3000;

        let mut system = cycle(NUM_STATES);
        system.finals.insert(0);

        let middle = State::from_index(NUM_STATES / 2);
        system.insert(middle, Symbol::new(1), middle);

        for index in 1..200 {
            let source = system.add_state();

            for target in [index, middle.index() + 2 * index] {
                let target = State::from_index(target);
                system.insert(source, Symbol::new(0), target);
            }
        }

        assert!(check(&system, |_| 0));
    }

    #[test]
    fn cycle_of_final_states() {
        let mut system = cycle(3000);
        system.finals = system.states().collect();
        assert!(!check(&system, |_| 0));
    }

    /// Adds states to a system with the symbols 0 and 1. The second of three new states simulates the third one, and
    /// the first one without it is equivalent to this one.
    fn add_similar_states(system: &mut System) {
        for target in (0..10).map(State::from) {
            let [first, second, simulated] = [0, 1, 2].map(|_| system.add_state());
            let next = State::from_index(target.index() + 1);
            system.insert(simulated, Symbol::new(0), next);
            system.insert(target, Symbol::new(1), next);
            system.insert(first, Symbol::new(0), target);
            system.insert(second, Symbol::new(0), target);
            system.insert(second, Symbol::new(0), simulated);
        }
    }

    #[test]
    fn few_similar_states() {
        const NUM_STATES: usize = 3000;

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
        let mut system = cycle(NUM_STATES);

        for state in system.states() {
            for _ in 0..2 {
                let symbol = random_symbol(&mut rng, 3);
                system.insert(state, symbol, random_state(&mut rng, NUM_STATES));
            }
        }

        system.finals = system.states().filter(|_| rng.random_bool(0.1)).collect();
        add_similar_states(&mut system);

        assert!(check(&system, |_| 0));
    }

    /// Nearly all short words are accepted from every state, so that they do not tell the states apart.
    #[test]
    fn few_similar_states_with_many_transitions() {
        const NUM_STATES: usize = 800;

        for (num_symbols, num_targets) in [(2, 4), (2, 6), (3, 8), (4, 10)] {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
            let num_transitions = num_targets * NUM_STATES;
            let mut system = random_system(&mut rng, NUM_STATES, num_symbols, num_transitions);
            add_similar_states(&mut system);

            assert!(check(&system, |_| 0));
        }
    }

    /// With one symbol, only the lengths of the accepted words tell states apart without formulas. A single final state
    /// is far from most states.
    #[test]
    fn few_similar_states_with_one_symbol() {
        const NUM_STATES: usize = 2000;

        for num_finals in [1, 20] {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
            let mut system = random_system(&mut rng, NUM_STATES, 1, 3 * NUM_STATES);
            system.finals = (0..num_finals).map(State::from).collect();

            assert!(check(&system, |_| 0));
        }
    }

    #[test]
    fn wide_posts() {
        const NUM_STATES: usize = 2000;

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
        let mut system = System::with_states(NUM_STATES);
        let mut later = |state| State::from_index(rng.random_range(state + 1..NUM_STATES));

        for state in 0..NUM_STATES - 1 {
            for symbol in (0..3).map(Symbol::new) {
                system.insert(State::from_index(state), symbol, later(state));
            }
        }

        for state in 0..4 {
            for _ in 0..200 {
                system.insert(State::from_index(state), Symbol::new(3), later(state));
            }
        }

        system.finals = system.states().filter(|_| rng.random_bool(0.1)).collect();

        // Every target simulates one without transitions, and the first one also one with a part of its transitions.
        for source in (0..4).map(State::from) {
            let first = system.first_target(source, Symbol::new(3));
            let next = system.first_target(first, Symbol::new(0));
            let [without_transitions, with_a_part] = [0, 1].map(|_| system.add_state());
            system.insert(with_a_part, Symbol::new(0), next);

            for target in [without_transitions, with_a_part] {
                system.insert(source, Symbol::new(3), target);
            }
        }

        assert!(check(&system, |_| 0));
    }

    /// Every state has transitions to all states, so all pairs of states are targets of the same post again and again.
    #[test]
    fn all_transitions() {
        const NUM_STATES: usize = 64;

        let mut system = System::with_states(NUM_STATES);

        for source in system.states() {
            for target in system.states() {
                system.insert(source, Symbol::new(0), target);
            }
        }

        assert!(!check(&system, |_| 0));

        let is_even = |state: &State| state.index().is_multiple_of(2);
        system.finals = system.states().filter(is_even).collect();
        assert!(!check(&system, |_| 0));
    }

    /// Every two sources have many common targets, which are compared for each pair of the sources.
    #[test]
    fn similar_states_with_many_common_targets() {
        const NUM_SIMILAR: u16 = 200;

        let mut system = System::default();
        let simulating = State::from(3 * NUM_SIMILAR);
        let last = State::from(3 * NUM_SIMILAR + 1);
        system.finals.insert(last);

        for index in 0..NUM_SIMILAR {
            let [source, common, distinct] =
                [0, 1, 2].map(|kind| State::from(kind * NUM_SIMILAR + index));

            for other in 0..NUM_SIMILAR {
                let target = State::from(NUM_SIMILAR + other);
                system.insert(source, Symbol::new(0), target);
            }

            system.insert(source, Symbol::new(0), distinct);
            system.insert(distinct, Symbol::new(1), common);
            system.insert(distinct, Symbol::new(1), simulating);
            system.insert(common, Symbol::from(2 + u32::from(index)), last);

            system.insert(simulating, Symbol::from(2 + u32::from(index)), last);
        }

        assert!(!check(&system, |_| 0));
    }

    /// The states with few symbols are compared with states with far more of them.
    #[test]
    fn states_with_many_more_symbols() {
        const NUM_SIMULATED: u16 = 200;
        const NUM_SYMBOLS: u32 = 1500;

        let mut system = System::default();
        let source = State::from(NUM_SIMULATED + 4);
        let last = State::from(NUM_SIMULATED + 5);
        system.finals.insert(last);

        for state in (0..NUM_SIMULATED + 4).map(State::from) {
            let first_symbol = if state < State::from(NUM_SIMULATED) {
                NUM_SYMBOLS
            } else {
                1
            };

            for symbol in (first_symbol..=NUM_SYMBOLS).map(Symbol::new) {
                system.insert(state, symbol, last);
            }

            system.insert(source, Symbol::new(0), state);
        }

        assert!(!check(&system, |_| 0));
    }
}
