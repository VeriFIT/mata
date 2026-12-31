//! Transitions that read from more than one level.
//!
//! Each [`JumpMode`] is one way to read them. A jump can be [replaced](Nft::unwind_jumps) by a path with a state on
//! each level, and such a path by a [jump](Nft::wind_jumps).

use std::borrow::Cow;
use std::cmp::Reverse;
use std::mem;

use super::{Nft, Transducer};
use crate::delta::{Entry, Post, in_order};
use crate::{Key, Level, LimitExceeded, Limits, State, Symbol, Transition};

/// What a jump reads. A jump is a transition that passes over levels.
///
/// A jump from level 0 to level 2 reads from the levels 0 and 1, and one from level 1 to level 0 from level 1 and all
/// levels after it. Under [`EPSILON`](Symbol::EPSILON) it reads nothing from any of them, whatever the mode is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum JumpMode {
    /// It reads its symbol from each of the levels. This is the default.
    #[default]
    RepeatSymbol,
    /// It reads its symbol from the first level and any one symbol from each of the others.
    AppendDontCares,
    /// There are no jumps. A function that meets one all the same repeats its symbol, unless it says otherwise.
    NoJump,
}

impl JumpMode {
    /// The key for what a jump under `key` reads from the levels after its first one.
    #[inline]
    pub(super) fn symbol_after<K: Key>(self, key: K) -> K {
        if self == JumpMode::AppendDontCares && !key.is_epsilon() {
            Symbol::DONT_CARE.into()
        } else {
            key
        }
    }
}

/// A transducer whose jumps read what the mode says.
///
/// All functions of a transducer that depend on its jumps do what the one of the same name here does in the default
/// mode. The ones that make or change a transducer have such a form beside them, whose name ends in `_as`.
#[derive(Clone, Copy, Debug)]
pub struct ReadAs<'a, K: Key = Symbol> {
    pub(super) nft: &'a Transducer<K>,
    pub(super) mode: JumpMode,
}

/// What becomes of the transitions under [`DONT_CARE`](Symbol::DONT_CARE) when jumps are unwound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DontCare<'a> {
    /// They stay.
    Keep,
    /// Each of them is replaced by a transition under every one of these symbols.
    ///
    /// `DONT_CARE` among them is left out.
    Replace(&'a [Symbol]),
}

impl DontCare<'_> {
    /// The symbols that replace `DONT_CARE`, without itself, unless it stays.
    pub(super) fn letters(self) -> Option<Vec<Symbol>> {
        match self {
            DontCare::Keep => None,
            DontCare::Replace(letters) => {
                let mut letters = in_order(letters);
                letters.retain(|&letter| letter != Symbol::DONT_CARE);

                Some(letters)
            }
        }
    }
}

impl<K: Key> Transducer<K> {
    /// This transducer with another reading of its jumps, which only the C++ library knows.
    #[doc(hidden)]
    #[must_use]
    pub fn read_as(&self, mode: JumpMode) -> ReadAs<'_, K> {
        ReadAs { nft: self, mode }
    }

    /// Whether some transition is a jump, which reads from more than one level.
    #[must_use]
    pub fn has_jumps(&self) -> bool {
        let has_jumps_from = |source| {
            let level = self.levels.level(source);

            self.automaton.delta[source]
                .successors()
                .any(|target| !self.levels.are_adjacent(level, self.levels.level(target)))
        };

        // With one level, every transition reads from this level only.
        self.levels.num_levels() > 1 && self.automaton.states().any(has_jumps_from)
    }

    /// The number of levels after the first one from which a transition reads.
    fn num_passed(&self, transition: Transition<K>) -> usize {
        let [source, target] =
            [transition.source, transition.target].map(|state| self.levels.level(state));

        self.levels.num_passed(source, target)
    }

    /// The sum of [`num_passed`](Transducer::num_passed) for the transitions from `source`.
    fn num_passed_from(&self, source: State) -> usize {
        let level = self.levels.level(source);

        self.automaton.delta[source]
            .successors()
            .map(|target| self.levels.num_passed(level, self.levels.level(target)))
            .sum()
    }

    /// Replaces every jump by a path that reads what the mode says and has a state on each level, but changes nothing
    /// if the transducer would exceed one of `limits`.
    pub(super) fn unwind_within(
        &mut self,
        mode: JumpMode,
        limits: &Limits,
    ) -> Result<(), LimitExceeded> {
        self.check_unwinding(mode, None, limits)?;
        self.unwind(mode);

        Ok(())
    }

    /// Checks the size without jumps, where `letters` replace [`DONT_CARE`](Symbol::DONT_CARE) if there are some.
    fn check_unwinding(
        &self,
        mode: JumpMode,
        letters: Option<&[Symbol]>,
        limits: &Limits,
    ) -> Result<(), LimitExceeded> {
        if *limits == Limits::NONE {
            return Ok(());
        }

        let num_symbols = |key: K| match letters {
            Some(letters) if key.first_symbol() == Symbol::DONT_CARE => letters.len(),
            _ => 1,
        };

        let mut num_states = self.num_states();
        let mut num_transitions: usize = 0;

        for transition in self.automaton.delta.transitions() {
            let num_passed = self.num_passed(transition);
            let key = transition.symbol;
            let num_after = num_passed.saturating_mul(num_symbols(mode.symbol_after(key)));

            num_states = num_states.saturating_add(num_passed);
            num_transitions = num_transitions
                .saturating_add(num_symbols(key))
                .saturating_add(num_after);
        }

        limits.check_size(num_states, num_transitions)
    }

    fn unwind(&mut self, mode: JumpMode) {
        let mut sources = Vec::new();
        let mut num_new_states = 0;

        for source in self.automaton.states() {
            let num_passed = self.num_passed_from(source);

            if num_passed > 0 {
                sources.push(source);
                num_new_states += num_passed;
            }
        }

        if sources.is_empty() {
            return;
        }

        self.automaton.delta.allocate(self.num_states());
        self.automaton.delta.reserve(num_new_states);
        let mut targets = Vec::new();

        for source in sources {
            let level = self.levels.level(source);
            let mut post = mem::take(&mut self.automaton.delta.posts_mut()[source]);

            for entry in post.entries_mut() {
                let key = mode.symbol_after(entry.key());
                let next = |&target: &State| self.push_path(level, key, target);
                targets.extend(entry.targets().iter().map(next));
                targets.sort_unstable();
                *entry = Entry::from_sorted(entry.key(), &targets);
                targets.clear();
            }

            self.automaton.delta.posts_mut()[source] = post;
        }
    }

    /// Adds a path to `target` that reads `key` and has a state on each level after `level`, and returns its first
    /// state, which is `target` if there is no level in between.
    fn push_path(&mut self, level: Level, key: K, target: State) -> State {
        let levels = level.index() + 1..self.levels.end(self.levels.level(target));

        levels.rev().fold(target, |next, level| {
            let state = State::from_index(self.automaton.delta.num_states());
            let entry = Entry::with_target(key, next);
            self.automaton.delta.push(Post::from_entry(entry));
            self.levels.set(state, Level::from_index(level));

            state
        })
    }
}

impl Nft {
    /// Whether [`unwind_jumps`](Nft::unwind_jumps) would change nothing.
    #[must_use]
    pub fn is_unwound(&self, dont_care: DontCare<'_>) -> bool {
        let is_replaced = |post: &Post| post.entry(Symbol::DONT_CARE).is_some();

        !self.has_jumps()
            && (dont_care == DontCare::Keep
                || !self.automaton.delta.posts().iter().any(is_replaced))
    }

    /// Replaces every jump by a path that reads the same and has a state on each level.
    ///
    /// The old states keep their numbers.
    ///
    /// ```
    /// use mata_core::Nft;
    /// use mata_core::nft::{DontCare, InsertError};
    ///
    /// // One state with a jump to itself that reads the letter a from both tapes.
    /// let mut nft = Nft::empty_word(2)?;
    /// nft.insert_identity(0, b"a")?;
    /// assert!(nft.has_jumps());
    ///
    /// let mut unwound = nft.clone();
    /// unwound.unwind_jumps(DontCare::Keep);
    /// assert!(!unwound.has_jumps());
    /// assert_eq!(unwound.num_states(), 2);
    /// assert!(unwound.is_equivalent_to(&nft)?);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unwind_jumps(&mut self, dont_care: DontCare<'_>) {
        Limits::unlimited(|limits| self.unwind_jumps_within(dont_care, limits));
    }

    /// Does the same as [`unwind_jumps`](Nft::unwind_jumps), but changes nothing if the transducer would exceed one of
    /// `limits`.
    ///
    /// A transition that replaces one under [`DONT_CARE`](Symbol::DONT_CARE) counts even if it is there already.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn unwind_jumps_within(
        &mut self,
        dont_care: DontCare<'_>,
        limits: &Limits,
    ) -> Result<(), LimitExceeded> {
        self.unwind_jumps_as(JumpMode::default(), dont_care, limits)
    }

    /// Does the same as [`unwind_jumps_within`](Nft::unwind_jumps_within) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `unwind_jumps_within`.
    #[doc(hidden)]
    pub fn unwind_jumps_as(
        &mut self,
        mode: JumpMode,
        dont_care: DontCare<'_>,
        limits: &Limits,
    ) -> Result<(), LimitExceeded> {
        let letters = dont_care.letters();
        self.check_unwinding(mode, letters.as_deref(), limits)?;
        self.unwind(mode);

        if let Some(letters) = letters {
            self.replace_dont_care(&letters);
        }

        Ok(())
    }

    /// Replaces paths by jumps that read the same, the opposite of [`unwind_jumps`](Nft::unwind_jumps).
    ///
    /// A state after level 0 whose transitions all have one symbol is passed over. A transition into it under the same
    /// symbol leads to its targets instead.
    ///
    /// The states that no transition enters any more stay until the next [`trim`](Transducer::trim).
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft};
    ///
    /// // Reads the letter a from both tapes.
    /// let mut nft = Nft::from_interleaved(Nfa::from_word(b"aa"), 2)?;
    /// nft.wind_jumps();
    /// assert!(nft.has_jumps());
    ///
    /// nft.trim();
    /// assert_eq!(nft.num_states(), 2);
    /// # Ok::<(), LevelError>(())
    /// ```
    pub fn wind_jumps(&mut self) {
        self.wind_jumps_as(JumpMode::default());
    }

    /// Does the same as [`wind_jumps`](Nft::wind_jumps) for jumps that read what the mode says.
    ///
    /// In the mode [`AppendDontCares`](JumpMode::AppendDontCares), a transition that does not read
    /// [`EPSILON`](Symbol::EPSILON) passes over the states whose transitions read [`DONT_CARE`](Symbol::DONT_CARE). In
    /// the mode [`NoJump`](JumpMode::NoJump), nothing changes.
    #[doc(hidden)]
    pub fn wind_jumps_as(&mut self, mode: JumpMode) {
        if mode == JumpMode::NoJump {
            return;
        }

        let can_pass = |state| {
            matches!(&*self.automaton.delta[state], [entry]
                if mode == JumpMode::RepeatSymbol || entry.key() == Symbol::DONT_CARE)
                && self.levels.level(state) != Level::ZERO
        };

        let passed = self.states().filter(|&state| can_pass(state));
        let mut passed = passed.collect::<Vec<_>>();

        if passed.is_empty() {
            return;
        }

        // A state comes after the ones that its transitions enter, so whole paths collapse.
        passed.sort_unstable_by_key(|&state| Reverse(self.levels.level(state)));
        let mut is_passed = vec![false; self.num_states()];

        for state in passed {
            self.pass_over_targets(state, mode, &is_passed);
            is_passed[state] = true;
        }

        for state in self.states().filter(|&state| !is_passed[state]) {
            self.pass_over_targets(state, mode, &is_passed);
        }
    }

    /// Replaces each transition under [`DONT_CARE`](Symbol::DONT_CARE) by one under each of `letters`.
    fn replace_dont_care(&mut self, letters: &[Symbol]) {
        for post in self.automaton.delta.posts_mut() {
            if let Some(entry) = post.take(Symbol::DONT_CARE) {
                let entries = letters.iter().map(|&letter| entry.with_key(letter));
                post.unite(&entries.collect());
            }
        }
    }

    /// Replaces the targets of `source` that are passed over by the targets of these.
    fn pass_over_targets(&mut self, source: State, mode: JumpMode, is_passed: &[bool]) {
        let delta = &mut self.automaton.delta;
        let mut targets = Vec::new();

        for index in 0..delta[source].len() {
            let entry = &delta[source][index];
            let symbol = entry.key();

            let targets_after = |target: State| {
                if !is_passed[target] {
                    return None;
                }

                let after = &delta[target][0];

                let is_same = match mode {
                    JumpMode::AppendDontCares => !symbol.is_epsilon(),
                    _ => after.key() == symbol,
                };

                is_same.then(|| after.targets())
            };

            let is_changed = |&target: &State| targets_after(target).is_some();

            if !entry.targets().iter().any(is_changed) {
                continue;
            }

            for &target in entry.targets() {
                match targets_after(target) {
                    Some(after) => targets.extend(after),
                    None => targets.push(target),
                }
            }

            targets.sort_unstable();
            targets.dedup();
            delta.posts_mut()[source].entries_mut()[index] = Entry::from_sorted(symbol, &targets);
            targets.clear();
        }
    }
}

impl<'a> ReadAs<'a> {
    /// The transducer as [`unwind_jumps`](Nft::unwind_jumps) with [`Keep`](DontCare::Keep) leaves it, borrowed if that
    /// changes nothing.
    pub(super) fn unwound(self) -> Cow<'a, Nft> {
        if !self.nft.has_jumps() {
            return Cow::Borrowed(self.nft);
        }

        let mut unwound = self.nft.clone();
        unwound.unwind(self.mode);

        Cow::Owned(unwound)
    }
}
