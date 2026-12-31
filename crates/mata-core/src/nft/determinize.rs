//! Determinization, minimization, and reductions that merge states on the same level.

use std::borrow::Cow;
use std::cmp::Ordering;

use indexmap::IndexSet;
use mata_types::collections::slices::{SliceTable, Slices};
use rustc_hash::FxBuildHasher;

use super::{DontCare, IntervalNft, JumpMode, Levels, Nft, NftPartition, Transducer};
use crate::delta::{Entry, Post, StateUnion};
use crate::nfa::{
    Determinization, Direction, Epsilon, Keyed, Minimization, MinimizationOptions,
    SubsetConstruction, Subsets,
};
use crate::simulation::Simulation;
use crate::{Key, KeyGroups, Level, LimitExceeded, Limits, Nfa, Renaming, State, Symbol};

/// How automata without jumps are minimized.
const OVER_SYMBOLS: MinimizationOptions = MinimizationOptions {
    algorithm: Minimization::Hopcroft,
    epsilon: Epsilon::Symbol,
};

/// How often [`reduce_by_bisimulation_with`](Nft::reduce_by_bisimulation_with) merges bisimilar states.
///
/// To merge states in one direction can make others bisimilar in the other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rounds {
    /// Once in one direction. Merging forward keeps what the transducer relates from each state on, and merging backward
    /// what it relates on the way to each state. The other variants keep neither, only what the transducer relates.
    Once(Direction),
    /// Backward and then forward.
    Both,
    /// In both directions in turns, until no states are bisimilar in either of them. This is the default.
    #[default]
    UntilStable,
}

impl<K: Key> Transducer<K> {
    /// Whether there is exactly one initial state, and at most one state to which a state gets by one symbol.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) is any symbol but [`EPSILON`](Symbol::EPSILON), so transitions under it lead to
    /// the same state as those under other symbols. This has to hold for states that no run reaches, too.
    #[must_use]
    pub fn is_deterministic(&self) -> bool {
        self.automaton.is_deterministic()
            && self.automaton.delta.posts().iter().all(|post| {
                post.entry(Symbol::DONT_CARE).is_none_or(|dont_care| {
                    post.iter()
                        .filter(|entry| !entry.key().is_epsilon())
                        .all(|entry| entry.targets() == dont_care.targets())
                })
            })
    }
}

/// A deterministic transducer while a subset construction builds it.
pub(super) struct SubsetDraft {
    pub(super) nft: Nft,
    /// What each state stands for.
    macrostates: SliceTable<State>,
    /// The number of states that have their transitions, which are the first ones.
    num_done: usize,
    /// Memory for a macrostate.
    buffer: Vec<State>,
}

impl SubsetDraft {
    pub(super) const NUM_INITIAL: usize = 1;

    pub(super) fn new(num_levels: usize) -> SubsetDraft {
        SubsetDraft {
            nft: Nft {
                automaton: Nfa::new(),
                levels: Levels::empty(num_levels),
            },
            macrostates: SliceTable::new(),
            num_done: 0,
            buffer: Vec::new(),
        }
    }

    /// The state for the macrostate that `fill` writes, and whether it is new. A new state is on `level`.
    pub(super) fn state_of(
        &mut self,
        level: Level,
        fill: impl FnOnce(&mut Vec<State>),
    ) -> (State, bool) {
        self.buffer.clear();
        fill(&mut self.buffer);

        let (index, is_new) = self.macrostates.find_or_insert(&self.buffer);
        let state = State::from_index(index);

        if is_new {
            self.nft.push_state(level);
        }

        (state, is_new)
    }

    /// The next state without transitions.
    pub(super) fn next_open(&mut self) -> Option<State> {
        if self.num_done == self.macrostates.num_slices() {
            return None;
        }

        let state = State::from_index(self.num_done);
        self.num_done += 1;

        Some(state)
    }

    pub(super) fn macrostate(&self, state: State) -> &[State] {
        self.macrostates.get(state.index())
    }
}

/// A subset construction that splits jumps where they pass over the level of another state.
struct Construction<'a> {
    nft: &'a Nft,
    /// A macrostate has sorted states of one level and then the numbers of the rests of jumps, sorted by their targets.
    draft: SubsetDraft,
    /// The symbols and the targets of the rests of jumps, which are numbered after the states.
    rests: IndexSet<(Symbol, State), FxBuildHasher>,
}

impl<'a> Construction<'a> {
    fn new(nft: &'a Nft) -> Construction<'a> {
        Construction {
            nft,
            draft: SubsetDraft::new(nft.levels.num_levels()),
            rests: IndexSet::default(),
        }
    }

    /// Adds all states and transitions of the result to the draft.
    fn run(mut self, limits: &Limits) -> Result<Construction<'a>, LimitExceeded> {
        let nft = self.nft;
        let initial = nft.automaton.initial.to_sorted();

        if initial.is_empty() {
            return Ok(self);
        }

        let first = self.state_of(&initial, Symbol::EPSILON);
        self.draft.nft.automaton.initial.insert(first);

        let mut unions = StateUnion::new();
        let mut moves = Vec::new();

        while let Some(source) = self.draft.next_open() {
            limits.check_construction(self.draft.nft.num_states(), SubsetDraft::NUM_INITIAL)?;
            let macrostate = self.draft.macrostate(source);
            let num_states = macrostate.partition_point(|state| state.index() < nft.num_states());
            let (states, rests) = macrostate.split_at(num_states);
            let rest = self.post_of(rests);
            let posts = states.iter().map(|&state| &nft.automaton.delta[state]);

            let mut groups = KeyGroups::new();
            groups.start(posts.chain([&rest]));

            while let Some((symbol, entries)) = groups.next_group() {
                let targets = unions.unite(entries.iter().map(|entry| entry.targets()));

                // The C++ API can leave entries without targets.
                if !targets.is_empty() {
                    moves.push((symbol, self.state_of(targets, symbol)));
                }
            }

            self.draft
                .nft
                .automaton
                .delta
                .append_all_moves(source, &mut moves);
        }

        Ok(self)
    }

    /// The state of the result for the sorted `targets` of transitions under `symbol`, which is new if there is none
    /// yet.
    ///
    /// It is on the nearest level of a target. The transitions to the other targets go on from there.
    fn state_of(&mut self, targets: &[State], symbol: Symbol) -> State {
        let levels = &self.nft.levels;

        let nearest = targets
            .iter()
            .map(|&target| levels.level(target))
            .min_by_key(|&level| levels.end(level))
            .unwrap_or_default();

        let is_near = |target: &State| levels.level(*target) == nearest;

        let (state, is_new) = self.draft.state_of(nearest, |macrostate| {
            macrostate.extend(targets.iter().copied().filter(is_near));

            if macrostate.len() < targets.len() {
                for &target in targets.iter().filter(|target| !is_near(target)) {
                    let (rest, _) = self.rests.insert_full((symbol, target));
                    macrostate.push(State::from_index(self.nft.num_states() + rest));
                }
            }
        });

        if is_new && nearest == Level::ZERO && self.nft.automaton.is_accepting(targets) {
            self.draft.nft.automaton.finals.insert(state);
        }

        state
    }

    /// The transitions under which `rests` of jumps go on. All of them have one symbol.
    fn post_of(&self, rests: &[State]) -> Post {
        let rests = rests
            .iter()
            .map(|rest| self.rests[rest.index() - self.nft.num_states()]);

        let Some((symbol, _)) = rests.clone().next() else {
            return Post::new();
        };

        let targets = rests.map(|(_, target)| target).collect::<Vec<_>>();

        Post::from_iter([Entry::from_sorted(symbol, &targets)])
    }

    /// The set of states of each state of the result, which is empty for the states that also have rests of jumps.
    fn subsets(&self) -> Subsets {
        let is_rest = |place: &State| place.index() >= self.nft.num_states();

        self.draft
            .macrostates
            .slices()
            .iter()
            .map(|macrostate| {
                if macrostate.last().is_some_and(is_rest) {
                    &[]
                } else {
                    macrostate
                }
            })
            .map(|states| states.iter().copied())
            .collect::<Slices<_>>()
            .into()
    }
}

impl Nft {
    /// A transducer for the same words that has at most one transition from every state under every symbol.
    ///
    /// A jump that passes over the level where another run goes on is split there, and what is left of it repeats the
    /// symbol. [`DONT_CARE`](Symbol::DONT_CARE) is a symbol like any other here. A transducer in which it stands for
    /// the others has to be [unwound](Nft::unwind_jumps) first.
    ///
    /// ```
    /// use mata_core::{LevelError, Levels, Nfa, Nft};
    ///
    /// // Relates a to b through the state 1, and a to a by a jump from 0 to 2.
    /// let automaton = Nfa {
    ///     delta: [(0, b'a', 1), (1, b'b', 2), (0, b'a', 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [2].into(),
    /// };
    ///
    /// let nft = Nft::new(automaton, Levels::new(2, [0, 1, 0]))?;
    /// assert!(!nft.is_deterministic());
    ///
    /// let deterministic = nft.determinize();
    /// assert!(deterministic.is_deterministic());
    /// assert!(!deterministic.has_jumps());
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize(&self) -> Nft {
        Limits::unlimited(|limits| self.determinize_within(limits))
    }

    /// Does the same as [`determinize`](Nft::determinize), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn determinize_within(&self, limits: &Limits) -> Result<Nft, LimitExceeded> {
        let nft = if self.is_layered() {
            self.determinize_layered(limits)?.0
        } else {
            Construction::new(self).run(limits)?.draft.nft
        };

        nft.automaton.check_limits(limits)?;

        Ok(nft)
    }

    /// The result of [`determinize`](Nft::determinize) and the set of states that each of its states stands for.
    ///
    /// The set is empty for a state that also stands for the rest of a jump.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn determinize_with_subsets(&self) -> (Nft, Subsets) {
        if self.is_layered() {
            return Limits::unlimited(|limits| self.determinize_layered(limits));
        }

        let construction = Limits::unlimited(|limits| Construction::new(self).run(limits));
        let subsets = construction.subsets();

        (construction.draft.nft, subsets)
    }

    /// Whether all states that runs over the same number of symbols lead to are on the same level.
    fn is_layered(&self) -> bool {
        // The C++ API can put initial and final states on other levels.
        let mut ends = self.automaton.initial.iter().chain(&self.automaton.finals);

        !self.automaton.initial.is_empty()
            && ends.all(|&state| self.levels.level(state) == Level::ZERO)
            && !self.has_jumps()
    }

    /// Determinizes the automaton, whose macrostates have states of one level only.
    fn determinize_layered(&self, limits: &Limits) -> Result<(Nft, Subsets), LimitExceeded> {
        let options = Determinization {
            construction: SubsetConstruction::Classical,
            ..Determinization::over_symbols()
        };

        let (automaton, macrostates) = self.automaton.construct(options, limits)?;
        let subsets = Subsets::from(macrostates);
        let levels = subsets.iter().map(|states| self.levels.level(states[0]));
        let levels = Levels::new(self.levels.num_levels(), levels);

        Ok((Nft { automaton, levels }, subsets))
    }
}

impl Nft {
    /// The deterministic transducer for the same words with the fewest states and without jumps.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) is a symbol like any other here. A transducer in which it stands for the others
    /// has to be [unwound](Nft::unwind_jumps) first.
    ///
    /// ```
    /// use mata_core::{Level, LevelError, Levels, Nfa, Nft};
    ///
    /// // Two states for the same words, and jumps that read a letter from both tapes.
    /// let automaton = Nfa {
    ///     delta: [(0, b'a', 1), (1, b'a', 0)].into(),
    ///     initial: [0].into(),
    ///     finals: [0, 1].into(),
    /// };
    ///
    /// let nft = Nft::new(automaton, Levels::new(2, [Level::ZERO; 2]))?;
    /// let minimal = nft.minimize();
    /// assert!(!minimal.has_jumps());
    /// assert_eq!(minimal.num_states(), 2);
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn minimize(&self) -> Nft {
        let unwound = self.read_as(JumpMode::default()).unwound();
        self.with_minimal(unwound.automaton.minimize_with(OVER_SYMBOLS))
    }

    /// Does the same as [`minimize`](Nft::minimize), but gives up if the minimal transducer exceeds one of `limits`, or
    /// if one without jumps or a deterministic one on the way does.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn minimize_within(&self, limits: &Limits) -> Result<Nft, LimitExceeded> {
        let mut unwound = self.clone();
        unwound.unwind_jumps_within(DontCare::Keep, limits)?;

        let minimal = unwound.automaton.merge_all_equivalent(limits)?;

        Ok(self.with_minimal(minimal))
    }

    /// The transducer with the minimal automaton of one without jumps.
    fn with_minimal(&self, automaton: Nfa) -> Nft {
        Nft::from_interleaved(automaton, self.levels.num_levels())
            .expect("all ways to a state of a trimmed transducer end on one level")
    }
}

impl Nft {
    /// The greatest forward simulation of the states, where states on different levels are not related.
    ///
    /// A state `q` simulates `p` if `q` is final or `p` is not, and for every transition from `p` to `r` there is one
    /// under the same symbol from `q` to a state that simulates `r`. Symbols are only compared, so
    /// [`DONT_CARE`](Symbol::DONT_CARE) is a symbol like any other.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn simulation(&self) -> Simulation {
        keyed(&self.automaton, &self.levels).simulation()
    }

    /// Merges the states that simulate each other and removes the transitions that another one makes superfluous,
    /// which are those to a state that another target under the same symbol simulates.
    ///
    /// Returns the transducer with the new number of every state. It reads the same tuples as before. States that no
    /// accepting run needs any more stay, and [`trim`](Nft::trim) removes them.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft};
    ///
    /// // The states 1 and 2 are on level 1 and have the same transition.
    /// let automaton = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'a', 2), (1, b'b', 3), (2, b'b', 3)].into(),
    ///     initial: [0].into(),
    ///     finals: [3].into(),
    /// };
    ///
    /// let nft = Nft::from_interleaved(automaton, 2)?;
    /// let (reduced, renaming) = nft.reduce_by_simulation();
    /// assert_eq!(reduced.num_states(), 3);
    /// assert_eq!(renaming.get(1), renaming.get(2));
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_simulation(&self) -> (Nft, Renaming) {
        let (automaton, renaming) = keyed(&self.automaton, &self.levels).reduce_by_simulation();
        let levels = merged_levels(&self.levels, &renaming);

        (Nft { automaton, levels }, renaming)
    }

    /// Merges bisimilar states until none are left, neither forward nor backward.
    ///
    /// Returns the transducer with the new number of every state. It reads the same tuples as before. States on
    /// different levels are not merged. Forward, bisimilar states have transitions to the same merged states and are
    /// both final or not. Backward, they have transitions from the same merged states and are both initial or not.
    ///
    /// ```
    /// use mata_core::{Nfa, Nft};
    ///
    /// // The words ac and bc, through different states.
    /// let automaton = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'b', 2), (1, b'c', 3), (2, b'c', 4)].into(),
    ///     initial: [0].into(),
    ///     finals: [3, 4].into(),
    /// };
    ///
    /// let (reduced, _) = Nft::from(automaton).reduce_by_bisimulation();
    /// assert_eq!(reduced.num_states(), 3);
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_bisimulation(&self) -> (Nft, Renaming) {
        self.reduce_by_bisimulation_with(Rounds::default())
    }

    /// Does the same as [`reduce_by_bisimulation`](Nft::reduce_by_bisimulation), but merges states only as often as
    /// `rounds` says.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_bisimulation_with(&self, rounds: Rounds) -> (Nft, Renaming) {
        let (directions, num_steps) = match rounds {
            Rounds::Once(direction) => ([direction; 2], 1),
            Rounds::Both => ([Direction::Backward, Direction::Forward], 2),
            Rounds::UntilStable => ([Direction::Forward, Direction::Backward], usize::MAX),
        };

        let mut reduced: Cow<'_, Nfa> = Cow::Borrowed(&self.automaton);
        let mut levels = Cow::Borrowed(&self.levels);
        let mut renaming = Renaming::merging(self.num_states(), 0..self.num_states());

        for (step, direction) in (0..num_steps).zip(directions.into_iter().cycle()) {
            let reads: Cow<'_, Nfa> = match direction {
                Direction::Forward => Cow::Borrowed(&*reduced),
                Direction::Backward => Cow::Owned(reduced.reverted()),
            };

            let classes = keyed(&reads, &levels).bisimulation();

            if classes.is_identity() {
                // The step before has left no bisimilar states in the other direction.
                if step > 0 {
                    break;
                }
            } else {
                let merged = reads.merged(&classes);

                reduced = Cow::Owned(match direction {
                    Direction::Forward => merged,
                    Direction::Backward => merged.reverted(),
                });

                levels = Cow::Owned(merged_levels(&levels, &classes));
                renaming = renaming
                    .then(&classes)
                    .expect("the classes are those of the last reduced automaton");
            }
        }

        let reduced = Nft {
            automaton: reduced.into_owned(),
            levels: levels.into_owned(),
        };

        (reduced, renaming)
    }
}

impl IntervalNft {
    /// Merges the states on the same level that simulate each other and removes transitions that others make
    /// superfluous.
    ///
    /// It works like [`reduce_by_simulation`](Nft::reduce_by_simulation) of a transducer over symbols. An interval
    /// stays whole only if no other one divides it.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions over the classes of an
    /// [`NftPartition`], or more than 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_simulation(&self) -> (IntervalNft, Renaming) {
        self.reduce_classes(Nft::reduce_by_simulation)
    }

    /// Does the same as [`reduce_by_bisimulation_with`](Nft::reduce_by_bisimulation_with) of a transducer over symbols.
    ///
    /// # Panics
    ///
    /// Under the conditions of [`reduce_by_simulation`](IntervalNft::reduce_by_simulation).
    #[doc(hidden)]
    #[must_use]
    pub fn reduce_by_bisimulation_with(&self, rounds: Rounds) -> (IntervalNft, Renaming) {
        self.reduce_classes(|nft| nft.reduce_by_bisimulation_with(rounds))
    }

    /// Reduces the transducer over the classes of symbols that no interval divides.
    fn reduce_classes(
        &self,
        reduce: impl FnOnce(&Nft) -> (Nft, Renaming),
    ) -> (IntervalNft, Renaming) {
        let intervals = self.automaton().delta.used_keys().iter().copied();
        let partition = intervals.collect::<NftPartition>();
        let (reduced, renaming) = reduce(&partition.to_nft(self));
        let reduced = partition.from_nft(&reduced);

        (reduced.expect("a reduction adds no symbols"), renaming)
    }
}

/// What decides by itself whether a state may simulate another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LevelKey {
    level: Level,
    is_final: bool,
}

impl PartialOrd for LevelKey {
    fn partial_cmp(&self, other: &LevelKey) -> Option<Ordering> {
        (self.level == other.level).then(|| self.is_final.cmp(&other.is_final))
    }
}

/// The automaton with the keys of its states, which are on `levels`.
fn keyed<'a>(nfa: &'a Nfa, levels: &Levels) -> Keyed<'a, LevelKey> {
    nfa.with_keys(|state| LevelKey {
        level: levels.level(state),
        is_final: nfa.finals.contains(state),
    })
}

/// The levels of merged states, which are those of their representatives.
fn merged_levels(levels: &Levels, classes: &Renaming) -> Levels {
    let of_classes = classes.representatives().map(|state| levels.level(state));
    Levels::new(levels.num_levels(), of_classes)
}
