//! Inclusion and equivalence of the words of transducers, and whether one accepts all words.
//!
//! The searches are those for automata with antichains. The one for inclusion pairs a place of one transducer with the
//! set of places that the other one can be in after the same word, so jumps need not be unwound, and transitions that
//! read any letter need not be spelled out. The one for universality needs only the sets.

use std::collections::BTreeSet;
use std::{iter, slice};

use rustc_hash::FxHashMap;

use super::levels::LevelGroups;
use super::places::{Places, Walk};
use super::{DontCare, JumpMode, LevelError, Nft, ReadAs};
use crate::delta::{Entry, Post, in_order};
use crate::nfa::{
    Antichain, Epsilon, InclusionAlgorithm, InclusionOptions, Macrostate, SetNode, Step, run_to,
};
use crate::{Delta, Level, LimitExceeded, Limits, Run, State, Symbol, Word};

/// How automata without jumps are compared.
const OVER_SYMBOLS: InclusionOptions = InclusionOptions {
    algorithm: InclusionAlgorithm::Antichains,
    epsilon: Epsilon::Symbol,
};

impl Nft {
    /// Whether `other` accepts every tuple of words that this transducer accepts.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) reads every symbol, even one that no transition names.
    ///
    /// The answer `true` is always right. The answer `false` can be wrong if the transducers have transitions under
    /// [`EPSILON`](Symbol::EPSILON). They are compared by their words with the symbols of all tapes in turns, where
    /// `EPSILON` is a symbol like any other, so one that reads two tapes in one round differs from one that reads them
    /// in two.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Nft, Symbol};
    ///
    /// // Pairs of equal words over a and b, and pairs of any two words of one length.
    /// let equal = Nft::identity(b"ab", 2)?;
    /// let mut any = Nft::empty_word(2)?;
    /// any.insert_transition(0, [Symbol::DONT_CARE; 2], 0)?;
    ///
    /// assert!(equal.is_included_in(&any)?);
    /// assert!(!any.is_included_in(&equal)?);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    pub fn is_included_in(&self, other: &Nft) -> Result<bool, LevelError> {
        let letters = self.letters_with(other);
        self.is_included_in_with(other, DontCare::Replace(&letters))
    }

    /// Whether `other` accepts every word that this transducer accepts, where `dont_care` says what
    /// [`DONT_CARE`](Symbol::DONT_CARE) stands for.
    ///
    /// A word has the symbols of all tapes in turns, and [`EPSILON`](Symbol::EPSILON) is a symbol like any other.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    pub fn is_included_in_with(
        &self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<bool, LevelError> {
        self.read_as(JumpMode::default())
            .is_included_in_with(other, dont_care)
    }

    /// A word that this transducer accepts and `other` rejects, or `None` if there is no such word.
    ///
    /// It compares the words of [`is_included_in`](Nft::is_included_in). The word need not be a shortest one, and it
    /// can have a symbol that neither transducer names, which stands for all of these.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft, Symbol};
    ///
    /// let only_a = Nft::identity(b"a", 2)?;
    /// let also_b = Nft::identity(b"ab", 2)?;
    ///
    /// assert_eq!(only_a.find_word_not_in(&also_b)?, None);
    /// assert_eq!(also_b.find_word_not_in(&only_a)?, Some(vec![Symbol::from('b'); 2]));
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if a path for the word would have [`MAX_STATES`](State::MAX_STATES) states or
    /// more.
    pub fn find_word_not_in(&self, other: &Nft) -> Result<Option<Word>, LevelError> {
        let run = self.find_run_not_in(other)?;
        Ok(run.map(|run| run.word))
    }

    /// Does the same as [`find_word_not_in`](Nft::find_word_not_in) for the words that
    /// [`is_included_in_with`](Nft::is_included_in_with) compares.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if a path for the word would have [`MAX_STATES`](State::MAX_STATES) states or
    /// more.
    pub fn find_word_not_in_with(
        &self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<Option<Word>, LevelError> {
        let run = self.find_run_not_in_with(other, dont_care)?;
        Ok(run.map(|run| run.word))
    }

    /// An accepting run of this transducer over the word of [`find_word_not_in`](Nft::find_word_not_in), or `None` if
    /// there is no such word.
    ///
    /// The path has the state before every symbol and after the last one, and nothing for a place inside a jump.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Nft, Symbol};
    ///
    /// // Pairs of equal words over a, and pairs that can also have b, which a jump reads from both tapes.
    /// let only_a = Nft::identity(b"a", 2)?;
    /// let mut also_b = only_a.clone();
    /// also_b.insert_identity(0, b"b")?;
    ///
    /// let run = also_b.find_run_not_in(&only_a)?.expect("there is such a word");
    /// assert_eq!(run.word, [Symbol::from('b'); 2]);
    /// assert_eq!(run.path, [Some(0.into()), None, Some(0.into())]);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if a path for the word would have [`MAX_STATES`](State::MAX_STATES) states or
    /// more.
    pub fn find_run_not_in(&self, other: &Nft) -> Result<Option<Run<Option<State>>>, LevelError> {
        let letters = self.letters_with(other);
        self.find_run_not_in_with(other, DontCare::Replace(&letters))
    }

    /// Does the same as [`find_run_not_in`](Nft::find_run_not_in) for the words that
    /// [`is_included_in_with`](Nft::is_included_in_with) compares.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if a path for the word would have [`MAX_STATES`](State::MAX_STATES) states or
    /// more.
    pub fn find_run_not_in_with(
        &self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<Option<Run<Option<State>>>, LevelError> {
        self.find_run_not_in_within(other, dont_care, &Limits::new())
    }

    /// Does the same as [`find_run_not_in_with`](Nft::find_run_not_in_with), but gives up if the word is longer than a
    /// path within `limits`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if the word is longer.
    pub fn find_run_not_in_within(
        &self,
        other: &Nft,
        dont_care: DontCare<'_>,
        limits: &Limits,
    ) -> Result<Option<Run<Option<State>>>, LevelError> {
        self.read_as(JumpMode::default())
            .find_run_not_in_within(other, dont_care, limits)
    }

    /// Whether the two transducers accept the same tuples of words.
    ///
    /// As with [`is_included_in`](Nft::is_included_in), the answer `true` is always right, and `false` can be wrong if
    /// there are transitions under [`EPSILON`](Symbol::EPSILON).
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    pub fn is_equivalent_to(&self, other: &Nft) -> Result<bool, LevelError> {
        let letters = self.letters_with(other);
        self.is_equivalent_to_with(other, DontCare::Replace(&letters))
    }

    /// Whether the two transducers accept the same words, the ones that
    /// [`is_included_in_with`](Nft::is_included_in_with) compares.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    pub fn is_equivalent_to_with(
        &self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<bool, LevelError> {
        self.read_as(JumpMode::default())
            .is_equivalent_to_with(other, dont_care)
    }

    /// Copies of two transducers with a level for each group of levels that they read alike, and the groups, if there
    /// are many more levels than states.
    ///
    /// Only a jump that reads any letters reads different ones from a group. One level is enough to tell it from other
    /// jumps, since they all read the level before the group too.
    fn with_merged_levels(&self, other: &Nft) -> Option<(LevelGroups, [Nft; 2])> {
        let groups = LevelGroups::of_many(&self.levels, &other.levels)?;
        let merged = [self, other].map(|nft| groups.merge_levels(nft));

        Some((groups, merged))
    }

    /// The letters that a transition of one of the two transducers names, and one that stands for all others.
    ///
    /// One is enough, since only transitions under `DONT_CARE` read the others, and none of them can compare two
    /// letters.
    fn letters_with(&self, other: &Nft) -> Vec<Symbol> {
        let used = [self, other].map(|nft| nft.automaton.delta.used_keys());
        let is_letter = |symbol: &Symbol| *symbol < Symbol::DONT_CARE;

        let mut letters = used
            .into_iter()
            .flatten()
            .copied()
            .filter(is_letter)
            .collect::<BTreeSet<_>>();

        let mut all = (0..).map(Symbol::new).take_while(is_letter);
        letters.extend(all.find(|symbol| !letters.contains(symbol)));

        letters.into_iter().collect()
    }
}

/// The places of a set from which a final state can be reached.
#[derive(Clone, Copy)]
struct UsefulSet<'s> {
    macrostate: Macrostate<'s>,
    level: Level,
    /// The length of a shortest word that is accepted from one of them, if there is one.
    distance: Option<usize>,
}

/// A place of the smaller transducer after some word. The set of a node has the places that the bigger one is in then.
#[derive(Clone, Copy)]
struct InclusionNode {
    step: Step,
    place: State,
    level: Level,
}

/// One of the two transducers.
struct NftOperand<'a> {
    places: Places<'a>,
    /// The length of a shortest word that is accepted from each state, if there is one.
    distances: Vec<Option<usize>>,
}

impl<'a> NftOperand<'a> {
    fn new(nft: ReadAs<'a>, dont_care: DontCare<'_>) -> NftOperand<'a> {
        let places = Places::new(nft, dont_care);
        let distances = distances_to_final(places.nft());

        NftOperand { places, distances }
    }

    fn is_included_in(&self, bigger: &NftOperand<'_>) -> bool {
        InclusionSearch::new(self, bigger).is_included()
    }

    /// The length of a shortest word that is accepted from a place on `level`, if there is one.
    #[inline]
    fn distance(&self, place: State, level: Level) -> Option<usize> {
        match self.places.cursor(place) {
            None => self.distances[place],
            Some((target, _)) => {
                let levels = self.places.levels();
                let num_left = levels.num_passed(level, levels.level(target)) + 1;

                Some(self.distances[target]?.saturating_add(num_left))
            }
        }
    }

    /// The part of a sorted set of places on `level` that matters.
    fn useful<'s>(&self, set: &'s mut Vec<State>, level: Level) -> UsefulSet<'s> {
        let mut least = None;

        set.retain(|&place| {
            let distance = self.distance(place, level);
            least = [least, distance].into_iter().flatten().min();

            distance.is_some()
        });

        UsefulSet {
            macrostate: Macrostate::new(set),
            level,
            distance: least,
        }
    }
}

/// The search for a word that only the smaller transducer accepts.
struct InclusionSearch<'a> {
    smaller: &'a NftOperand<'a>,
    bigger: &'a NftOperand<'a>,
    nodes: Vec<SetNode<InclusionNode>>,
    /// The nodes to be processed.
    stack: Vec<usize>,
    /// The nodes that have a set, for each state of the smaller transducer.
    antichains: Vec<Antichain>,
    /// The same for each cursor on each level.
    cursor_antichains: FxHashMap<(State, Level), Antichain>,
}

impl<'a> InclusionSearch<'a> {
    fn new(smaller: &'a NftOperand<'a>, bigger: &'a NftOperand<'a>) -> InclusionSearch<'a> {
        InclusionSearch {
            smaller,
            bigger,
            nodes: Vec::new(),
            stack: Vec::new(),
            antichains: vec![Antichain::default(); smaller.places.nft().num_states()],
            cursor_antichains: FxHashMap::default(),
        }
    }

    fn find_counterexample(mut self) -> Option<Run<Option<State>>> {
        if self.is_included() {
            return None;
        }

        let mut run = run_to(
            self.nodes.len() - 1,
            |node| self.nodes[node].data.step,
            |node| self.state_at(self.nodes[node].data.place),
        );

        self.complete_run(&mut run);

        Some(run)
    }

    /// Continues the run to the last node with a shortest way to a final state.
    fn complete_run(&self, run: &mut Run<Option<State>>) {
        let places = &self.smaller.places;
        let last = self.nodes[self.nodes.len() - 1].data;
        let mut place = last.place;
        let mut level = last.level;
        let num_left = self.smaller.distance(place, level).unwrap_or_default();

        for distance in (0..num_left).rev() {
            let post = places.post(place, level);
            level = places.levels().after(level);

            let (symbol, target) = post
                .moves()
                .find(|&(_, target)| self.smaller.distance(target, level) == Some(distance))
                .expect("the place reaches a final state");

            run.word.push(if places.reads_any(symbol) {
                places.letters()[0]
            } else {
                symbol
            });

            run.path.push(self.state_at(target));
            place = target;
        }
    }

    /// The state at a place, or nothing inside a jump.
    fn state_at(&self, place: State) -> Option<State> {
        Some(place).filter(|&place| self.smaller.places.cursor(place).is_none())
    }

    /// Whether the inclusion holds. If not, the place of the last node accepts a word that its set does not accept.
    fn is_included(&mut self) -> bool {
        let smaller = self.smaller;
        let bigger = self.bigger;

        let initial = &bigger.places.nft().automaton.initial;
        let mut initial = initial.to_sorted();
        let set = bigger.useful(&mut initial, Level::ZERO);

        for state in &smaller.places.nft().automaton.initial {
            let step = Step::root(self.nodes.len());

            if self.meets_counterexample(step, slice::from_ref(state), set) {
                return false;
            }
        }

        let mut walk = Walk::new(&bigger.places);

        while let Some(parent) = self.stack.pop() {
            let node = &self.nodes[parent];

            let Some(set) = node.set() else {
                continue;
            };

            let InclusionNode { place, level, .. } = node.data;
            walk.start(set, level);
            let post = smaller.places.post(place, level);

            if self.leads_to_counterexample(parent, &post, &mut walk) {
                return false;
            }
        }

        true
    }

    /// Visits the nodes after `parent`, whose set is in `walk` and whose place has the transitions `post`, until one of
    /// them is a counterexample.
    fn leads_to_counterexample(&mut self, parent: usize, post: &Post, walk: &mut Walk<'_>) -> bool {
        let smaller = self.smaller;
        let bigger = self.bigger;
        let places = &smaller.places;
        let level = walk.level();

        let any = match places.letters() {
            [] => &[],
            _ => post.targets(Symbol::DONT_CARE),
        };

        // If the bigger transducer reads some letter only as any letter, its set after this letter is a subset of those
        // after all others. This letter is enough then.
        let mut least = None;

        if !any.is_empty() {
            let mut letters = places.letters().iter().copied();
            least = letters.find(|&letter| !walk.has(letter));
            walk.restart();
        }

        let is_spelled_out = !any.is_empty() && least.is_none();

        for entry in post {
            let symbol = entry.key();

            if places.reads_any(symbol) || is_spelled_out && places.is_letter(symbol) {
                continue;
            }

            let set = bigger.useful(walk.after(symbol), level);

            if self.meets_counterexample(Step { parent, symbol }, entry.targets(), set) {
                return true;
            }
        }

        // The nodes with the least set are the last ones, so that the search goes on with them.
        if let Some(symbol) = least {
            let set = bigger.useful(walk.after_any(), level);
            return self.meets_counterexample(Step { parent, symbol }, any, set);
        }

        if is_spelled_out {
            walk.restart();

            for &symbol in places.letters() {
                let step = Step { parent, symbol };
                let set = bigger.useful(walk.after(symbol), level);

                if self.meets_counterexample(step, post.targets(symbol), set)
                    || self.meets_counterexample(step, any, set)
                {
                    return true;
                }
            }
        }

        false
    }

    /// Visits the nodes of `targets` with one set until one of them is a counterexample, which becomes the last node.
    fn meets_counterexample(&mut self, step: Step, targets: &[State], set: UsefulSet<'_>) -> bool {
        let UsefulSet {
            macrostate, level, ..
        } = set;

        for &place in targets {
            let Some(distance) = self.smaller.distance(place, level) else {
                continue;
            };

            let node = InclusionNode { step, place, level };

            // A shortest word accepted from the place is too short for the set.
            if set.distance.is_none_or(|least| distance < least) {
                self.nodes.push(SetNode::without_set(node));
                return true;
            }

            let antichain = match self.antichains.get_mut(place.index()) {
                Some(antichain) => antichain,
                None => self.cursor_antichains.entry((place, level)).or_default(),
            };

            if !antichain.covers(&self.nodes, macrostate) {
                let index = self.nodes.len();
                self.nodes.push(SetNode::new(macrostate, node));
                antichain.insert(&mut self.nodes, macrostate, index);
                self.stack.push(index);
            }
        }

        false
    }
}

impl ReadAs<'_> {
    /// Does the same as [`is_included_in_with`](Nft::is_included_in_with) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `is_included_in_with`.
    pub fn is_included_in_with(
        self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<bool, LevelError> {
        self.nft.check_num_levels(other)?;

        if self.nft.is_unwound(dont_care) && other.is_unwound(dont_care) {
            let nfa = &self.nft.automaton;
            return Ok(nfa.is_included_in_with(&other.automaton, OVER_SYMBOLS));
        }

        if let Some((_, [left, right])) = self.nft.with_merged_levels(other) {
            return left
                .read_as(self.mode)
                .is_included_in_with(&right, dont_care);
        }

        let [smaller, bigger] =
            [self.nft, other].map(|nft| NftOperand::new(nft.read_as(self.mode), dont_care));

        Ok(smaller.is_included_in(&bigger))
    }

    /// Does the same as [`find_run_not_in_within`](Nft::find_run_not_in_within) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `find_run_not_in_within`.
    pub fn find_run_not_in_within(
        self,
        other: &Nft,
        dont_care: DontCare<'_>,
        limits: &Limits,
    ) -> Result<Option<Run<Option<State>>>, LevelError> {
        self.nft.check_num_levels(other)?;

        let check_len = |run: Option<&Run<Option<State>>>| {
            run.map_or(Ok(()), |run| limits.check_word(run.word.len()))
        };

        if self.nft.is_unwound(dont_care) && other.is_unwound(dont_care) {
            let nfa = &self.nft.automaton;
            let run = nfa.find_run_not_in_with(&other.automaton, OVER_SYMBOLS);
            let run = run.map(Run::from);
            check_len(run.as_ref())?;

            return Ok(run);
        }

        if let Some((groups, [left, right])) = self.nft.with_merged_levels(other) {
            let run = left
                .read_as(self.mode)
                .find_run_not_in_within(&right, dont_care, limits)?;

            let run = run.map(|run| groups.split_run(&run, self.nft.levels.num_levels(), limits));

            return run.transpose().map_err(LevelError::from);
        }

        let [smaller, bigger] =
            [self.nft, other].map(|nft| NftOperand::new(nft.read_as(self.mode), dont_care));

        let run = InclusionSearch::new(&smaller, &bigger).find_counterexample();
        check_len(run.as_ref())?;

        Ok(run)
    }

    /// Does the same as [`is_equivalent_to_with`](Nft::is_equivalent_to_with) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `is_equivalent_to_with`.
    pub fn is_equivalent_to_with(
        self,
        other: &Nft,
        dont_care: DontCare<'_>,
    ) -> Result<bool, LevelError> {
        self.nft.check_num_levels(other)?;

        if self.nft.is_unwound(dont_care) && other.is_unwound(dont_care) {
            let nfa = &self.nft.automaton;
            return Ok(nfa.is_equivalent_to_with(&other.automaton, OVER_SYMBOLS));
        }

        if let Some((_, [left, right])) = self.nft.with_merged_levels(other) {
            return left
                .read_as(self.mode)
                .is_equivalent_to_with(&right, dont_care);
        }

        let [left, right] =
            [self.nft, other].map(|nft| NftOperand::new(nft.read_as(self.mode), dont_care));

        Ok(left.is_included_in(&right) && right.is_included_in(&left))
    }
}

/// A part of a word, one symbol and then another one on all other levels.
#[derive(Clone, Copy)]
struct Segment {
    first: Symbol,
    rest: Symbol,
    len: usize,
}

/// A part of a word that leads to a set of places on `level`.
struct UniversalityNode {
    /// The node before and what is read in between, or nothing if the search starts here.
    step: Option<(usize, Segment)>,
    level: Level,
}

/// The search for a word that a transducer does not accept.
struct UniversalitySearch<'p> {
    places: &'p Places<'p>,
    letters: &'p [Symbol],
    nodes: Vec<SetNode<UniversalityNode>>,
    /// The nodes to be processed.
    stack: Vec<usize>,
    /// The nodes that have a set, for each level.
    antichains: FxHashMap<Level, Antichain>,
}

impl<'p> UniversalitySearch<'p> {
    fn new(places: &'p Places<'p>, letters: &'p [Symbol]) -> UniversalitySearch<'p> {
        UniversalitySearch {
            places,
            letters,
            nodes: Vec::new(),
            stack: Vec::new(),
            antichains: FxHashMap::default(),
        }
    }

    /// The parts of a word that is rejected, if there is one.
    fn find_rejected(mut self) -> Option<Vec<Segment>> {
        let places = self.places;
        let initial = places.nft().automaton.initial.to_sorted();

        if !places.is_accepting(&initial) {
            return Some(Vec::new());
        }

        self.add_node(None, Level::ZERO, &initial);
        let mut walk = Walk::new(places);

        while let Some(parent) = self.stack.pop() {
            let node = &self.nodes[parent];
            let level = node.data.level;

            let Some(set) = node.set() else {
                continue;
            };

            let event = places.next_event(set, level);
            let len = places.levels().num_passed(level, event) + 1;

            if len == 1 {
                walk.start(set, level);

                for &letter in self.letters {
                    let segment = Segment {
                        first: letter,
                        rest: letter,
                        len,
                    };

                    if self.rejects(parent, segment, event, walk.after(letter)) {
                        return Some(self.segments_to(parent, segment));
                    }
                }

                continue;
            }

            // Different letters are read only by the jumps under any letter. That is a subset of what other words lead
            // to, so these need no visit.
            let (first, rest) = match *self.letters {
                [] => unreachable!("only a letter leads into a jump"),
                [letter] => (letter, letter),
                [rest, first, ..] => (first, rest),
            };

            let segment = Segment { first, rest, len };
            let set = places.follow(set, event, |symbol| {
                places.reads_any(symbol) || first == rest && symbol == first
            });

            if self.rejects(parent, segment, event, &set) {
                return Some(self.segments_to(parent, segment));
            }
        }

        None
    }

    /// Whether no word goes on from `set`, or the word that leads to it ends there and is rejected.
    ///
    /// Otherwise the search goes on with the set unless it has got a subset.
    fn rejects(&mut self, parent: usize, segment: Segment, level: Level, set: &[State]) -> bool {
        if set.is_empty() || level == Level::ZERO && !self.places.is_accepting(set) {
            return true;
        }

        let macrostate = Macrostate::new(set);
        let is_covered = self
            .antichains
            .get(&level)
            .is_some_and(|antichain| antichain.covers(&self.nodes, macrostate));

        if !is_covered {
            self.add_node(Some((parent, segment)), level, set);
        }

        false
    }

    fn add_node(&mut self, step: Option<(usize, Segment)>, level: Level, set: &[State]) {
        let node = self.nodes.len();
        let macrostate = Macrostate::new(set);
        self.nodes
            .push(SetNode::new(macrostate, UniversalityNode { step, level }));

        let antichain = self.antichains.entry(level).or_default();
        antichain.insert(&mut self.nodes, macrostate, node);
        self.stack.push(node);
    }

    /// The segments of the word to `node` and `last`, continued to the end of the last round through the levels.
    fn segments_to(&self, node: usize, last: Segment) -> Vec<Segment> {
        let mut node = node;
        let mut segments = vec![last];

        while let Some((parent, segment)) = self.nodes[node].data.step {
            segments.push(segment);
            node = parent;
        }

        segments.reverse();
        let levels = self.places.levels();
        let level = segments.iter().fold(Level::ZERO, |level, segment| {
            levels.after_rounds(level, segment.len)
        });

        if level != Level::ZERO {
            segments.push(Segment {
                first: self.letters[0],
                rest: self.letters[0],
                len: levels.num_levels() - level.index(),
            });
        }

        segments
    }
}

impl Nft {
    /// Whether the transducer accepts every word over `symbols`.
    ///
    /// The words are those of [`find_rejected_word`](Nft::find_rejected_word).
    #[must_use]
    pub fn is_universal(&self, symbols: impl IntoIterator<Item: Into<Symbol>>) -> bool {
        self.find_rejected(&in_order(symbols)).is_none()
    }

    /// A word over `symbols` that the transducer rejects, or `None` if there is no such word.
    ///
    /// A word has the symbols of all tapes in turns, and as many on each. It need not be a shortest one.
    /// [`EPSILON`](Symbol::EPSILON) is a symbol like any other here.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) stands for all of `symbols` and is itself not in the words. If it is the only
    /// one of `symbols`, it is a letter that all transitions read but those under `EPSILON`.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// // Pairs of equal words over a and b.
    /// let nft = Nft::identity(b"ab", 2)?;
    /// assert!(nft.is_universal(b"a"));
    ///
    /// let word = nft.find_rejected_word(b"ab").expect("there are pairs of different words");
    /// assert_ne!(word[0], word[1]);
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn find_rejected_word(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Option<Word> {
        self.find_rejected(&in_order(symbols)).map(to_word)
    }

    /// Does the same as [`find_rejected_word`](Nft::find_rejected_word), but gives up if the word is longer than a path
    /// within `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the word is longer.
    pub fn find_rejected_word_within(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        limits: &Limits,
    ) -> Result<Option<Word>, LimitExceeded> {
        let Some(segments) = self.find_rejected(&in_order(symbols)) else {
            return Ok(None);
        };

        let len = segments.iter().map(|segment| segment.len);
        limits.check_word(len.fold(0, usize::saturating_add))?;

        Ok(Some(to_word(segments)))
    }

    /// The parts of a rejected word over the sorted `symbols`, if there is one.
    fn find_rejected(&self, symbols: &[Symbol]) -> Option<Vec<Segment>> {
        let mode = JumpMode::default();

        if symbols == [Symbol::DONT_CARE] {
            let nft = self.with_one_letter();
            let places = Places::new(nft.read_as(mode), DontCare::Keep);

            return UniversalitySearch::new(&places, symbols).find_rejected();
        }

        let dont_care = DontCare::Replace(symbols);
        let places = Places::new(self.read_as(mode), dont_care);

        UniversalitySearch::new(&places, places.letters()).find_rejected()
    }

    /// The same transducer with all symbols but `EPSILON` replaced by `DONT_CARE`.
    fn with_one_letter(&self) -> Nft {
        let with_one_letter = |post: &Post| {
            post.iter()
                .map(|entry| {
                    let symbol = entry.key().max(Symbol::DONT_CARE);
                    Entry::from_sorted(symbol, entry.targets())
                })
                .collect()
        };

        let posts = self.automaton.delta.posts().iter().map(with_one_letter);
        let delta = Delta::from_posts(posts.collect());

        self.with_automaton(self.automaton.with_delta(delta))
    }
}

/// The length of a shortest word that is accepted from each state, if there is one.
//
// All words from a state to the next one on level 0 have the same length, so the states are visited by the number of
// rounds through the levels.
fn distances_to_final(nft: &Nft) -> Vec<Option<usize>> {
    let predecessors = nft.automaton.predecessors();
    let mut distances = vec![None; nft.num_states()];
    let mut round_starts = nft.automaton.finals.to_vec();
    let mut stack = Vec::new();
    let mut num_symbols = 0_usize;

    for &state in &round_starts {
        distances[state] = Some(0);
    }

    while !round_starts.is_empty() {
        num_symbols = num_symbols.saturating_add(nft.levels.num_levels());
        stack.append(&mut round_starts);

        while let Some(state) = stack.pop() {
            for &source in predecessors.of(state) {
                if distances[source].is_some() {
                    continue;
                }

                let level = nft.levels.level(source);
                distances[source] = Some(num_symbols - level.index());

                if level == Level::ZERO {
                    round_starts.push(source);
                } else {
                    stack.push(source);
                }
            }
        }
    }

    distances
}

/// The word that consists of `segments`.
fn to_word(segments: Vec<Segment>) -> Word {
    segments
        .into_iter()
        .flat_map(|segment| {
            iter::once(segment.first).chain(iter::repeat_n(segment.rest, segment.len - 1))
        })
        .collect()
}
