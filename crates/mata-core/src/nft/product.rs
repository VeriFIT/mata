//! Products of two transducers.
//!
//! A state of a product stands for a pair of states. If one transducer takes a longer jump than the other one, it waits
//! until the other one has caught up. [`SymbolBuilder`] and [`IntervalBuilder`] say where it waits in each mode.

use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};

use mata_types::collections::Visited;
use mata_types::collections::pair_table::PairTable;
use rustc_hash::FxHashMap;

use super::{IntervalNft, JumpMode, LevelError, Levels, Nft, ReadAs, Transducer};
use crate::delta::{Common, Entry, IntervalPostBuilder, Post};
use crate::{
    Automaton, Delta, Interval, IntervalNfa, Key, Level, LimitExceeded, Limits, Nfa, Product,
    SparseSet, State, Symbol,
};

/// How a product pairs a transition under [`EPSILON`](Symbol::EPSILON) of one of the transducers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EpsilonPairing {
    /// With a transition under `EPSILON` of the other one. This is the default.
    #[default]
    Own,
    /// With a transition under `EPSILON` of the other one, or with none if it stays on its level.
    ///
    /// Only a transducer with one level has such transitions. With several levels, a transition from level 0 to level 0
    /// is a jump.
    OwnOrNone,
    /// With a transition of the other one under `EPSILON` or [`DONT_CARE`](Symbol::DONT_CARE).
    OwnOrDontCare,
}

/// Which transitions a product takes together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProductOptions {
    /// What becomes of transitions under [`EPSILON`](Symbol::EPSILON).
    pub epsilon: EpsilonPairing,
    /// The first auxiliary state of each transducer, if they have such states. The product leaves out pairs of a state
    /// from the first one on and a state from the second one on, unless both states are initial.
    pub first_auxiliary: Option<[State; 2]>,
}

/// The product of transducers over symbols while it is built.
///
/// If one of the transducers takes a longer jump than the other one, it waits until the other one has caught up. In the
/// mode `AppendDontCares` it waits at the end of the jump, and the other one meets `DONT_CARE` or `EPSILON` until then.
/// In the other modes it waits at the start, and next time it has to read the same symbol again.
struct SymbolBuilder<'a, F> {
    nfts: [&'a Nft; 2],
    mode: JumpMode,
    options: ProductOptions,
    is_final: F,
    /// With more states, no more pairs are added, as the product is too large.
    most_states: usize,
    /// The states for pairs without a symbol for the one that waits.
    states: PairTable,
    /// The states for pairs with a symbol for the one that waits.
    waiting_states: FxHashMap<([State; 2], Symbol), State>,
    pairs: Vec<(State, State)>,
    /// The posts of all states, empty for a state on the stack.
    posts: Vec<Post>,
    levels: Levels,
    finals: SparseSet,
    /// The states without a post yet and their symbols for the one that waits.
    stack: Vec<(State, Option<Symbol>)>,
    /// The post of the state from the stack.
    post: Post,
    /// The targets of the next entry in any order.
    targets: Vec<State>,
}

impl<'a, F: Fn(State, State) -> bool> SymbolBuilder<'a, F> {
    fn new(
        nfts: [&'a Nft; 2],
        mode: JumpMode,
        options: ProductOptions,
        most_states: usize,
        is_final: F,
    ) -> SymbolBuilder<'a, F> {
        let [left, right] = nfts;

        SymbolBuilder {
            nfts,
            mode,
            options,
            is_final,
            most_states,
            states: PairTable::new(left.num_states(), right.num_states()),
            waiting_states: FxHashMap::default(),
            pairs: Vec::new(),
            posts: Vec::new(),
            levels: Levels::empty(left.levels.num_levels()),
            finals: SparseSet::new(),
            stack: Vec::new(),
            post: Post::new(),
            targets: Vec::new(),
        }
    }

    fn build(mut self) -> Product<Nft> {
        let [left, right] = self.nfts.map(|nft| &nft.automaton.initial);
        let mut initial = SparseSet::new();

        for &left in left {
            for &right in right {
                let state = self.add_state([left, right], Level::ZERO);
                self.states.insert(left, right, state);
                self.stack.push((state, None));
                initial.insert(state);
            }
        }

        while let Some((state, pending)) = self.stack.pop() {
            let (left, right) = self.pairs[state];
            self.expand([left, right], pending);
            self.posts[state].append_all(&mut self.post);
        }

        let automaton = Nfa {
            delta: Delta::from_posts(self.posts),
            initial,
            finals: self.finals,
        };

        Product {
            automaton: Nft {
                automaton,
                levels: self.levels,
            },
            pairs: self.pairs,
        }
    }

    /// Adds the transitions of a pair to `post`.
    fn expand(&mut self, sources: [State; 2], pending: Option<Symbol>) {
        let levels = self.levels_of(sources);

        if levels[0] == levels[1] || self.mode != JumpMode::AppendDontCares {
            self.move_both(sources, levels, pending);
        } else {
            self.move_later(sources, levels, pending);
        }
    }

    /// Adds the transitions that both transducers take together, or one of them alone under `EPSILON`.
    fn move_both(&mut self, sources: [State; 2], levels: [Level; 2], pending: Option<Symbol>) {
        let nfts = self.nfts;
        let posts = [0, 1].map(|side| &nfts[side].automaton.delta[sources[side]]);
        let dont_cares = posts.map(|post| post.entry(Symbol::DONT_CARE));

        // The transducer that waits inside of a jump goes on under the symbol of this jump.
        let waiting = usize::from(levels[0] > levels[1]);
        let goes_on =
            |entries: [&Entry; 2]| pending.is_none_or(|symbol| entries[waiting].key() == symbol);

        for (left, right) in Common::new(posts[0], posts[1]) {
            if goes_on([left, right]) {
                self.pair_targets(sources, levels, [left, right]);
                self.finish_entry(left.key());
            }
        }

        let is_round = levels == [Level::ZERO; 2] && self.levels.num_levels() > 1;

        if self.options.epsilon == EpsilonPairing::OwnOrNone && pending.is_none() && !is_round {
            for side in [0, 1] {
                self.move_alone(sources, levels, side);
                self.finish_entry(Symbol::EPSILON);
            }
        }

        for side in [0, 1] {
            let Some(dont_care) = dont_cares[side] else {
                continue;
            };

            for entry in posts[1 - side] {
                let symbol = entry.key();
                let entries = on_side(side, dont_care, entry);

                if symbol != Symbol::DONT_CARE
                    && self.matches(symbol, Symbol::DONT_CARE)
                    && goes_on(entries)
                {
                    self.pair_targets(sources, levels, entries);
                    self.finish_entry(symbol);
                }
            }
        }
    }

    /// Gathers the pairs of targets of two entries that are read together.
    fn pair_targets(&mut self, sources: [State; 2], levels: [Level; 2], entries: [&Entry; 2]) {
        for &left in entries[0].targets() {
            if self.pairs.len() > self.most_states {
                return;
            }

            for &right in entries[1].targets() {
                self.add_targets(sources, levels, [left, right], entries);
            }
        }
    }

    /// Gathers the pair that two transitions lead to, unless one of them ends before the other transducer.
    #[inline]
    fn add_targets(
        &mut self,
        sources: [State; 2],
        levels: [Level; 2],
        mut targets: [State; 2],
        entries: [&Entry; 2],
    ) {
        let target_levels = self.levels_of(targets);
        let is_too_short = |side: usize| {
            target_levels[side] != Level::ZERO && target_levels[side] <= levels[1 - side]
        };

        if is_too_short(0) || is_too_short(1) {
            return;
        }

        let longer = match self.end(target_levels[0]).cmp(&self.end(target_levels[1])) {
            Ordering::Less => 1,
            Ordering::Equal => {
                self.add_target(targets, None);
                return;
            }
            Ordering::Greater => 0,
        };

        let symbol = entries[longer].key();

        let pending = if self.mode == JumpMode::AppendDontCares {
            symbol.is_epsilon().then_some(symbol)
        } else {
            targets[longer] = sources[longer];
            Some(symbol)
        };

        self.add_target(targets, pending);
    }

    /// Gathers the pairs after a transition of one transducer under `EPSILON` while the other one stays where it is.
    fn move_alone(&mut self, sources: [State; 2], levels: [Level; 2], side: usize) {
        let nft = self.nfts[side];

        for &target in nft.automaton.delta[sources[side]].epsilon_targets() {
            if nft.levels.level(target) == levels[1 - side] {
                let mut targets = sources;
                targets[side] = target;
                self.add_target(targets, None);
            }
        }
    }

    /// Adds the transitions of the transducer on the lower level, while the other one waits at the end of its jump.
    fn move_later(&mut self, sources: [State; 2], levels: [Level; 2], pending: Option<Symbol>) {
        let ends = levels.map(|level| self.end(level));
        let side = usize::from(ends[0] > ends[1]);
        let nft = self.nfts[side];
        let padding = pending.unwrap_or(Symbol::DONT_CARE);

        for entry in &nft.automaton.delta[sources[side]] {
            let symbol = entry.key();

            if !self.matches(padding, symbol) {
                continue;
            }

            for &target in entry.targets() {
                let end = self.end(nft.levels.level(target));

                let pending = match end.cmp(&ends[1 - side]) {
                    Ordering::Less => pending,
                    Ordering::Equal => None,
                    Ordering::Greater => symbol.is_epsilon().then_some(symbol),
                };

                let mut targets = sources;
                targets[side] = target;
                self.add_target(targets, pending);
            }

            let symbol = if symbol == Symbol::DONT_CARE {
                padding
            } else {
                symbol
            };

            self.finish_entry(symbol);
        }
    }

    /// Whether transitions under the two symbols can be taken together.
    fn matches(&self, first: Symbol, second: Symbol) -> bool {
        first == second
            || ((first == Symbol::DONT_CARE || second == Symbol::DONT_CARE)
                && (self.options.epsilon == EpsilonPairing::OwnOrDontCare
                    || !(first.is_epsilon() || second.is_epsilon())))
    }

    /// Gathers the state for a pair, a new one if there is none, unless both are auxiliary.
    #[inline]
    fn add_target(&mut self, pair: [State; 2], pending: Option<Symbol>) {
        let is_auxiliary = |first: [State; 2]| (0..2).all(|side| pair[side] >= first[side]);

        if self.options.first_auxiliary.is_some_and(is_auxiliary) {
            return;
        }

        let known = match pending {
            Some(symbol) => self.waiting_states.get(&(pair, symbol)).copied(),
            None => self.states.get(pair[0], pair[1]),
        };

        let state = known.unwrap_or_else(|| self.add_pair(pair, pending));
        self.targets.push(state);
    }

    fn add_pair(&mut self, pair: [State; 2], pending: Option<Symbol>) -> State {
        let state = self.add_state(pair, level_of_pair(self.mode, self.levels_of(pair)));

        if let Some(symbol) = pending {
            self.waiting_states.insert((pair, symbol), state);
        } else {
            self.states.insert(pair[0], pair[1], state);
        }

        self.stack.push((state, pending));

        state
    }

    fn add_state(&mut self, [left, right]: [State; 2], level: Level) -> State {
        let state = State::from_index(self.pairs.len());
        self.pairs.push((left, right));
        self.posts.push(Post::new());
        self.levels.set(state, level);

        if (self.is_final)(left, right) {
            self.finals.insert(state);
        }

        state
    }

    /// Moves the gathered targets into the entry of `post` under `symbol`.
    fn finish_entry(&mut self, symbol: Symbol) {
        if self.targets.is_empty() {
            return;
        }

        if self.post.last().is_some_and(|last| last.key() >= symbol)
            && let Some(old) = self.post.take(symbol)
        {
            self.targets.extend_from_slice(old.targets());
        }

        self.targets.sort_unstable();
        self.targets.dedup();
        self.post
            .push_or_merge(Entry::from_sorted(symbol, &self.targets));

        self.targets.clear();
    }

    fn levels_of(&self, pair: [State; 2]) -> [Level; 2] {
        [0, 1].map(|side| self.nfts[side].levels.level(pair[side]))
    }

    /// The place of a level in a round, where level 0 comes last.
    fn end(&self, level: Level) -> usize {
        self.levels.end(level)
    }
}

impl Nft {
    /// The product of the two transducers, with the pairs of states that they can reach together.
    ///
    /// A pair is final if both states are on level 0 and `is_final` holds for them. The two transducers read every
    /// symbol together, and [`DONT_CARE`](Symbol::DONT_CARE) matches every symbol but [`EPSILON`](Symbol::EPSILON).
    ///
    /// Two states can stand for the same pair if one of the transducers is inside of a jump.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn product(
        &self,
        other: &Nft,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Nft>, LevelError> {
        self.product_with(other, ProductOptions::default(), is_final)
    }

    /// Does the same as [`product`](Nft::product), where `options` say which transitions are taken together.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn product_with(
        &self,
        other: &Nft,
        options: ProductOptions,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Nft>, LevelError> {
        let is_final = self.final_on_level_zero(other, is_final);

        self.read_as(JumpMode::default())
            .product_with_inner_finals(other, options, is_final)
    }

    /// Does the same as [`product`](Nft::product), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions than `limits` allow.
    pub fn product_within(
        &self,
        other: &Nft,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Nft>, LevelError> {
        self.check_num_levels(other)?;
        let is_final = self.final_on_level_zero(other, is_final);
        let mode = JumpMode::default();
        let options = ProductOptions::default();

        self.pair_states(other, mode, options, limits, is_final)
            .map_err(LevelError::from)
    }

    /// The product of two transducers with the same number of levels.
    fn pair_states(
        &self,
        other: &Nft,
        mode: JumpMode,
        options: ProductOptions,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Nft>, LimitExceeded> {
        let num_initial = self.check_initial_pairs(other, limits)?;
        let most_states = limits.most_states(num_initial);
        let product =
            SymbolBuilder::new([self, other], mode, options, most_states, is_final).build();
        product.automaton.automaton.check_limits(limits)?;

        Ok(product)
    }

    /// A transducer for the words that both transducers accept, as a product whose final states are pairs of final
    /// states.
    ///
    /// If one of them has no initial or no final states, the result has no states.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft, Symbol};
    ///
    /// // One relates a to any symbol, and the other one any symbol to b.
    /// let [a, b] = b"ab".map(Symbol::from);
    /// let left = Nft::from_interleaved(Nfa::from_word([a, Symbol::DONT_CARE]), 2)?;
    /// let right = Nft::from_interleaved(Nfa::from_word([Symbol::DONT_CARE, b]), 2)?;
    ///
    /// // Both relate a to b.
    /// let common = left.intersection(&right)?.automaton;
    /// let words = common.words().collect::<Vec<_>>();
    /// assert_eq!(words, [[a, b]]);
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn intersection(&self, other: &Nft) -> Result<Product<Nft>, LevelError> {
        self.intersection_with(other, ProductOptions::default())
    }

    /// Does the same as [`intersection`](Nft::intersection), where `options` say which transitions are taken together.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn intersection_with(
        &self,
        other: &Nft,
        options: ProductOptions,
    ) -> Result<Product<Nft>, LevelError> {
        self.read_as(JumpMode::default())
            .intersection_with(other, options)
    }

    /// Does the same as [`intersection`](Nft::intersection), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions than `limits` allow.
    pub fn intersection_within(
        &self,
        other: &Nft,
        limits: &Limits,
    ) -> Result<Product<Nft>, LevelError> {
        self.check_num_levels(other)?;
        let mode = JumpMode::default();
        let options = ProductOptions::default();

        self.pair_final_states(other, mode, options, limits)
            .map_err(LevelError::from)
    }

    /// The intersection of two transducers with the same number of levels.
    pub(super) fn pair_final_states(
        &self,
        other: &Nft,
        mode: JumpMode,
        options: ProductOptions,
        limits: &Limits,
    ) -> Result<Product<Nft>, LimitExceeded> {
        if let Some(product) = self.empty_product(other) {
            return Ok(product);
        }

        self.pair_states(other, mode, options, limits, self.final_in_both(other))
    }
}

/// The product of transducers over intervals while it is built.
///
/// If one of the transducers takes a longer jump than the other one, it waits until the other one has caught up. In the
/// mode `AppendDontCares` it waits at the end of the jump, and the other one meets `DONT_CARE` or `EPSILON` until then.
///
/// In the other modes it waits at the start, and the other one has to read the same symbol again. A state cannot
/// remember an interval for this, since every transition from it would read any symbol of the interval. So the product
/// follows the other transducer at once until both are on one level, and all that becomes one transition under the
/// symbols that are left. Levels grow on the way, so this ends. Only if the symbol is `DONT_CARE` or `EPSILON`, the
/// pair gets a state that waits for it.
struct IntervalBuilder<'a, F> {
    nfts: [&'a IntervalNft; 2],
    mode: JumpMode,
    epsilon: EpsilonPairing,
    is_final: F,
    /// With more states, no more pairs are added, as the product is too large.
    most_states: usize,
    /// The states for pairs without a symbol for the one that waits.
    states: PairTable,
    /// The states for pairs with `DONT_CARE` or `EPSILON` for the one that waits.
    waiting_states: FxHashMap<([State; 2], Symbol), State>,
    /// The final state on each level for final pairs inside of jumps.
    jump_ends: BTreeMap<Level, State>,
    /// The pair of every state. The states of `jump_ends` have the first one that they stand for.
    pairs: Vec<(State, State)>,
    levels: Levels,
    finals: SparseSet,
    /// The posts of all states, empty for a state on the stack.
    posts: Vec<Post<Interval>>,
    /// The states without a post yet with their pairs and symbols for the one that waits.
    stack: Vec<(State, [State; 2], Option<Symbol>)>,
    /// The transitions of the state from the stack.
    moves: IntervalPostBuilder,
    /// The jumps from this state that are not followed yet, as the symbols that they can still read and the pair that
    /// they have reached.
    jumps: VecDeque<(Interval, [State; 2])>,
}

impl<'a, F: Fn(State, State) -> bool> IntervalBuilder<'a, F> {
    fn new(
        nfts: [&'a IntervalNft; 2],
        mode: JumpMode,
        epsilon: EpsilonPairing,
        most_states: usize,
        is_final: F,
    ) -> IntervalBuilder<'a, F> {
        let [left, right] = nfts;

        IntervalBuilder {
            nfts,
            mode,
            epsilon,
            is_final,
            most_states,
            states: PairTable::new(left.num_states(), right.num_states()),
            waiting_states: FxHashMap::default(),
            jump_ends: BTreeMap::new(),
            pairs: Vec::new(),
            levels: Levels::empty(left.levels.num_levels()),
            finals: SparseSet::new(),
            posts: Vec::new(),
            stack: Vec::new(),
            moves: IntervalPostBuilder::new(),
            jumps: VecDeque::new(),
        }
    }

    /// The product and its final states inside of jumps.
    fn build(mut self) -> (Product<IntervalNft>, Vec<State>) {
        let [left, right] = self.nfts.map(|nft| &nft.automaton.initial);
        let mut initial = SparseSet::new();

        for &left in left {
            for &right in right {
                let state = self.add_state([left, right], Level::ZERO);
                self.states.insert(left, right, state);
                self.stack.push((state, [left, right], None));
                initial.insert(state);
            }
        }

        while let Some((state, pair, pending)) = self.stack.pop() {
            self.expand(pair, pending);

            // Most states have no jumps.
            if !self.jumps.is_empty() {
                self.follow_jumps();
            }

            self.posts[state] = self.moves.build();
        }

        let automaton = IntervalNfa {
            delta: Delta::from_posts(self.posts),
            initial,
            finals: self.finals,
        };

        let product = Product {
            automaton: IntervalNft {
                automaton,
                levels: self.levels,
            },
            pairs: self.pairs,
        };

        (product, self.jump_ends.into_values().collect())
    }

    /// Collects the transitions of a pair.
    fn expand(&mut self, sources: [State; 2], pending: Option<Symbol>) {
        let levels = self.levels_of(sources);

        if levels[0] != levels[1] && self.mode == JumpMode::AppendDontCares {
            self.move_later(sources, levels, pending);
            return;
        }

        let posts = self.posts_of(sources);

        match pending {
            None => self.move_both(sources, levels),
            Some(Symbol::DONT_CARE) => {
                // The one that waits is on the lower level.
                let waiting = usize::from(levels[0] >= levels[1]);

                if let Some(any) = wildcard(posts[waiting]) {
                    self.match_any(sources, waiting, any, posts[1 - waiting]);
                }
            }
            Some(symbol) => {
                if let [Some(left), Some(right)] = posts.map(|post| post.entry(symbol)) {
                    self.pair_targets(sources, [left, right], symbol.into());
                }
            }
        }
    }

    /// Collects the transitions that both transducers take together, or one of them alone under `EPSILON`.
    fn move_both(&mut self, sources: [State; 2], levels: [Level; 2]) {
        let posts = self.posts_of(sources);

        for (left, right) in posts[0].common(posts[1]) {
            let shared = left.key().shared_with(right.key());
            self.pair_targets(sources, [left, right], shared);
        }

        let is_round = levels == [Level::ZERO; 2] && self.levels.num_levels() > 1;

        if self.epsilon == EpsilonPairing::OwnOrNone && !is_round {
            for side in [0, 1] {
                self.move_alone(sources, levels, side);
            }
        }

        for side in [0, 1] {
            if let Some(any) = wildcard(posts[side]) {
                self.match_any(sources, side, any, posts[1 - side]);
            }
        }
    }

    /// Pairs the entry `any`, which reads any symbol, of the transducer `side` with all `others` of the other one.
    fn match_any(
        &mut self,
        sources: [State; 2],
        side: usize,
        any: &Entry<Interval>,
        others: &[Entry<Interval>],
    ) {
        for other in others {
            if !other.key().is_epsilon() {
                self.pair_targets(sources, on_side(side, any, other), other.key());
            }
        }
    }

    /// Collects the transitions under `interval` to the pairs of targets of two entries that are read together, unless
    /// one of them ends before the other transducer.
    ///
    /// The sources are the pair of the current state or a pair inside of a jump from there.
    fn pair_targets(
        &mut self,
        sources: [State; 2],
        entries: [&Entry<Interval>; 2],
        interval: Interval,
    ) {
        let levels = self.levels_of(sources);
        let is_too_short = |level: Level, other: Level| level != Level::ZERO && level <= other;

        for &left in entries[0].targets() {
            if self.pairs.len() > self.most_states {
                return;
            }

            let left_level = self.nfts[0].levels.level(left);

            if is_too_short(left_level, levels[1]) {
                continue;
            }

            for &right in entries[1].targets() {
                let right_level = self.nfts[1].levels.level(right);

                if is_too_short(right_level, levels[0]) {
                    continue;
                }

                let mut targets = [left, right];

                let longer = match self.end(left_level).cmp(&self.end(right_level)) {
                    Ordering::Less => 1,
                    Ordering::Equal => {
                        self.move_to(interval, targets, None);
                        continue;
                    }
                    Ordering::Greater => 0,
                };

                if self.mode == JumpMode::AppendDontCares {
                    let pending = interval.is_epsilon().then_some(Symbol::EPSILON);
                    self.move_to(interval, targets, pending);

                    continue;
                }

                targets[longer] = sources[longer];

                match entries[longer].key().start() {
                    symbol @ (Symbol::DONT_CARE | Symbol::EPSILON) => {
                        self.move_to(interval, targets, Some(symbol));
                    }
                    _ => self.jumps.push_back((interval, targets)),
                }
            }
        }
    }

    /// Follows the jumps from the current state to all their ends.
    fn follow_jumps(&mut self) {
        // Many ways through the levels can lead to the same pair.
        let mut followed = Visited::new();

        while let Some((interval, pair)) = self.jumps.pop_front() {
            if followed.insert((pair, interval)) {
                self.go_on(interval, pair);
            }
        }
    }

    /// Goes on from a pair inside of a jump, which has read the same symbol of `interval` from every level so far.
    fn go_on(&mut self, interval: Interval, pair: [State; 2]) {
        if (self.is_final)(pair[0], pair[1]) {
            let [left, right] = self.levels_of(pair);
            let end = self.jump_end(pair, left.max(right));
            self.moves.insert(interval, end);
        }

        let posts = self.posts_of(pair);
        let entries = posts.map(|post| &post[post.overlapping(interval)]);

        for (left, right) in Common::new(entries[0], entries[1]) {
            let shared = left.key().shared_with(right.key()).shared_with(interval);
            self.pair_targets(pair, [left, right], shared);
        }

        for side in [0, 1] {
            if let Some(any) = wildcard(posts[side]) {
                for other in entries[1 - side] {
                    let shared = other.key().shared_with(interval);
                    self.pair_targets(pair, on_side(side, any, other), shared);
                }
            }
        }
    }

    /// Collects the transitions of one transducer under `EPSILON` while the other one stays where it is.
    fn move_alone(&mut self, sources: [State; 2], levels: [Level; 2], side: usize) {
        let nft = self.nfts[side];

        for &target in nft.automaton.delta[sources[side]].targets(Symbol::EPSILON) {
            if nft.levels.level(target) == levels[1 - side] {
                let mut targets = sources;
                targets[side] = target;
                self.move_to(Interval::EPSILON, targets, None);
            }
        }
    }

    /// Collects the transitions of the transducer on the lower level, while the other one waits at the end of its jump.
    fn move_later(&mut self, sources: [State; 2], levels: [Level; 2], pending: Option<Symbol>) {
        let ends = levels.map(|level| self.end(level));
        let side = usize::from(ends[0] > ends[1]);
        let nft = self.nfts[side];

        for entry in &nft.automaton.delta[sources[side]] {
            // A jump under `EPSILON` reads this from all levels, and any other one `DONT_CARE`, which does not match
            // it.
            if entry.key().is_epsilon() != pending.is_some() {
                continue;
            }

            for &target in entry.targets() {
                let is_at_end = self.end(nft.levels.level(target)) == ends[1 - side];
                let mut targets = sources;
                targets[side] = target;
                self.move_to(entry.key(), targets, pending.filter(|_| !is_at_end));
            }
        }
    }

    /// Collects a transition to the state for a pair, a new one if there is none.
    #[inline]
    fn move_to(&mut self, interval: Interval, pair: [State; 2], pending: Option<Symbol>) {
        let num_states = self.pairs.len();
        let next = || State::from_index(num_states);

        let state = match pending {
            Some(symbol) => *self
                .waiting_states
                .entry((pair, symbol))
                .or_insert_with(next),
            None => self.states.get_or_insert_with(pair[0], pair[1], next),
        };

        if state.index() == num_states {
            self.add_state(pair, level_of_pair(self.mode, self.levels_of(pair)));
            self.stack.push((state, pair, pending));
        }

        self.moves.insert(interval, state);
    }

    fn add_state(&mut self, [left, right]: [State; 2], level: Level) -> State {
        let state = self.push_state((left, right), level);

        if (self.is_final)(left, right) {
            self.finals.insert(state);
        }

        state
    }

    /// The final state on `level` for final pairs inside of jumps such as this one, a new one if there is none.
    fn jump_end(&mut self, [left, right]: [State; 2], level: Level) -> State {
        if let Some(&state) = self.jump_ends.get(&level) {
            return state;
        }

        let state = self.push_state((left, right), level);
        self.finals.insert(state);
        self.jump_ends.insert(level, state);

        state
    }

    fn push_state(&mut self, pair: (State, State), level: Level) -> State {
        let state = State::from_index(self.pairs.len());
        self.pairs.push(pair);
        self.posts.push(Post::new());
        self.levels.set(state, level);

        state
    }

    fn levels_of(&self, pair: [State; 2]) -> [Level; 2] {
        [0, 1].map(|side| self.nfts[side].levels.level(pair[side]))
    }

    /// The place of a level in a round, where level 0 comes last.
    fn end(&self, level: Level) -> usize {
        self.levels.end(level)
    }

    fn posts_of(&self, pair: [State; 2]) -> [&'a Post<Interval>; 2] {
        [0, 1].map(|side| &self.nfts[side].automaton.delta[pair[side]])
    }
}

impl IntervalNft {
    /// The product of the two transducers, with the pairs of states that they can reach together.
    ///
    /// It reads the same words as the [`product`](Nft::product) of transducers over symbols, but has no state for a
    /// pair inside of a jump that repeats a symbol of an interval. Instead, one transition of the product leads to the
    /// end of the jump.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) matches any symbol only if an interval starts with it.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn product(
        &self,
        other: &IntervalNft,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<IntervalNft>, LevelError> {
        self.product_with(other, ProductOptions::default(), is_final)
    }

    /// Does the same as [`product`](IntervalNft::product), where `options` say which transitions are taken together.
    ///
    /// With auxiliary states or [`OwnOrDontCare`](EpsilonPairing::OwnOrDontCare), the transducers are paired symbol by
    /// symbol.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn product_with(
        &self,
        other: &IntervalNft,
        options: ProductOptions,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<IntervalNft>, LevelError> {
        let is_final = self.final_on_level_zero(other, is_final);
        let nft = self.read_as(JumpMode::default());
        let (product, _) = nft.product_with_inner_finals(other, options, is_final)?;

        Ok(product)
    }

    /// Does the same as [`product`](IntervalNft::product), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions than `limits` allow.
    pub fn product_within(
        &self,
        other: &IntervalNft,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<IntervalNft>, LevelError> {
        self.check_num_levels(other)?;
        let is_final = self.final_on_level_zero(other, is_final);
        let mode = JumpMode::default();
        let options = ProductOptions::default();
        let (product, _) = self.pair_states(other, mode, options, limits, is_final)?;

        Ok(product)
    }

    /// The product of two transducers with the same number of levels, and its final states inside of jumps.
    fn pair_states(
        &self,
        other: &IntervalNft,
        mode: JumpMode,
        options: ProductOptions,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<(Product<IntervalNft>, Vec<State>), LimitExceeded> {
        if options.epsilon == EpsilonPairing::OwnOrDontCare || options.first_auxiliary.is_some() {
            let product = self.to_nft_within(limits)?.pair_states(
                &other.to_nft_within(limits)?,
                mode,
                options,
                limits,
                is_final,
            )?;

            let product = Product {
                automaton: (&product.automaton).into(),
                pairs: product.pairs,
            };

            return Ok((product, Vec::new()));
        }

        let num_initial = self.check_initial_pairs(other, limits)?;
        let most_states = limits.most_states(num_initial);
        let builder =
            IntervalBuilder::new([self, other], mode, options.epsilon, most_states, is_final);
        let (product, jump_ends) = builder.build();
        product.automaton.automaton.check_limits(limits)?;

        Ok((product, jump_ends))
    }

    /// A transducer for the words that both transducers accept, as a product whose final states are pairs of final
    /// states.
    ///
    /// If one of them has no initial or no final states, the result has no states.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNft};
    ///
    /// // Pairs of equal words over an interval.
    /// let identity = |start: u32, end: u32| {
    ///     let mut nft = IntervalNft::empty_word(2)?;
    ///     nft.insert_identity(0, [Interval::new(start, end)?])?;
    ///
    ///     Ok::<IntervalNft, Box<dyn std::error::Error>>(nft)
    /// };
    ///
    /// let common = identity(10, 29)?.intersection(&identity(20, 39)?)?.automaton;
    /// assert_eq!(common.automaton().delta.used_keys(), [Interval::new(20_u32, 29_u32)?]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn intersection(&self, other: &IntervalNft) -> Result<Product<IntervalNft>, LevelError> {
        self.intersection_with(other, ProductOptions::default())
    }

    /// Does the same as [`intersection`](IntervalNft::intersection), where `options` say which transitions are taken
    /// together.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn intersection_with(
        &self,
        other: &IntervalNft,
        options: ProductOptions,
    ) -> Result<Product<IntervalNft>, LevelError> {
        let nft = self.read_as(JumpMode::default());
        let (product, _) = nft.intersection_with_inner_finals(other, options)?;

        Ok(product)
    }

    /// Does the same as [`intersection`](IntervalNft::intersection), but gives up if the result exceeds one of
    /// `limits`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels, and
    /// [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions than `limits` allow.
    pub fn intersection_within(
        &self,
        other: &IntervalNft,
        limits: &Limits,
    ) -> Result<Product<IntervalNft>, LevelError> {
        self.check_num_levels(other)?;
        let mode = JumpMode::default();
        let options = ProductOptions::default();
        let (product, _) = self.pair_final_states(other, mode, options, limits)?;

        Ok(product)
    }

    /// The intersection of two transducers with the same number of levels, and its final states inside of jumps.
    fn pair_final_states(
        &self,
        other: &IntervalNft,
        mode: JumpMode,
        options: ProductOptions,
        limits: &Limits,
    ) -> Result<(Product<IntervalNft>, Vec<State>), LimitExceeded> {
        if let Some(product) = self.empty_product(other) {
            return Ok((product, Vec::new()));
        }

        self.pair_states(other, mode, options, limits, self.final_in_both(other))
    }
}

impl ReadAs<'_> {
    /// Does the same as [`product_with`](Nft::product_with), but a pair on any level is final if `is_final` holds for
    /// it.
    ///
    /// The C++ API allows final states inside of a round.
    ///
    /// # Errors
    ///
    /// The errors of `product_with`.
    pub fn product_with_inner_finals(
        self,
        other: &Nft,
        options: ProductOptions,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Nft>, LevelError> {
        self.nft.check_num_levels(other)?;

        self.nft
            .pair_states(other, self.mode, options, &Limits::NONE, is_final)
            .map_err(LevelError::from)
    }

    /// Does the same as [`intersection_with`](Nft::intersection_with) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `intersection_with`.
    pub fn intersection_with(
        self,
        other: &Nft,
        options: ProductOptions,
    ) -> Result<Product<Nft>, LevelError> {
        self.nft.check_num_levels(other)?;

        self.nft
            .pair_final_states(other, self.mode, options, &Limits::NONE)
            .map_err(LevelError::from)
    }
}

impl ReadAs<'_, Interval> {
    /// Does the same as [`product_with`](IntervalNft::product_with), but a pair on any level is final if `is_final`
    /// holds for it.
    ///
    /// For all such pairs inside of jumps that would not get a state, the product has one final state on each level.
    /// The second part of the result is these states. Each of them comes with only one of its pairs.
    ///
    /// The C++ API allows final states inside of a round.
    ///
    /// # Errors
    ///
    /// The errors of `product_with`.
    pub fn product_with_inner_finals(
        self,
        other: &IntervalNft,
        options: ProductOptions,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<(Product<IntervalNft>, Vec<State>), LevelError> {
        self.nft.check_num_levels(other)?;

        self.nft
            .pair_states(other, self.mode, options, &Limits::NONE, is_final)
            .map_err(LevelError::from)
    }

    /// Does the same as [`intersection_with`](IntervalNft::intersection_with) for transducers with final states on any
    /// level.
    ///
    /// The result has the parts that [`product_with_inner_finals`](ReadAs::product_with_inner_finals) returns.
    ///
    /// # Errors
    ///
    /// The errors of `intersection_with`.
    pub fn intersection_with_inner_finals(
        self,
        other: &IntervalNft,
        options: ProductOptions,
    ) -> Result<(Product<IntervalNft>, Vec<State>), LevelError> {
        self.nft.check_num_levels(other)?;

        self.nft
            .pair_final_states(other, self.mode, options, &Limits::NONE)
            .map_err(LevelError::from)
    }
}

impl<K: Key> Transducer<K> {
    /// The condition `is_final` for pairs of states on level 0, which does not hold for any others.
    fn final_on_level_zero(
        &self,
        other: &Transducer<K>,
        is_final: impl Fn(State, State) -> bool,
    ) -> impl Fn(State, State) -> bool {
        move |left, right| {
            self.levels.level(left) == Level::ZERO
                && other.levels.level(right) == Level::ZERO
                && is_final(left, right)
        }
    }

    /// The condition that both states of a pair are final.
    fn final_in_both(&self, other: &Transducer<K>) -> impl Fn(State, State) -> bool {
        move |left, right| {
            self.automaton.finals.contains(left) && other.automaton.finals.contains(right)
        }
    }

    /// The number of pairs of initial states, which all are states of a product or a composition, if the limits allow
    /// it.
    pub(super) fn check_initial_pairs(
        &self,
        other: &Transducer<K>,
        limits: &Limits,
    ) -> Result<usize, LimitExceeded> {
        let [left, right] = [self, other].map(|nft| nft.automaton.initial.len());
        let num_pairs = left.saturating_mul(right);
        limits.check_construction(num_pairs, num_pairs)?;

        Ok(num_pairs)
    }

    /// The product without states, if one of the two transducers has no initial or no final state.
    fn empty_product(&self, other: &Transducer<K>) -> Option<Product<Transducer<K>>> {
        let has_no_word = |nft: &Transducer<K>| {
            nft.automaton.initial.is_empty() || nft.automaton.finals.is_empty()
        };

        (has_no_word(self) || has_no_word(other)).then(|| Product {
            automaton: Transducer {
                automaton: Automaton::new(),
                levels: Levels::empty(self.levels.num_levels()),
            },
            pairs: Vec::new(),
        })
    }
}

/// The level of the state of a product for two states on these levels.
fn level_of_pair(mode: JumpMode, [left, right]: [Level; 2]) -> Level {
    if mode != JumpMode::AppendDontCares || left == Level::ZERO || right == Level::ZERO {
        left.max(right)
    } else {
        left.min(right)
    }
}

/// The entry of `DONT_CARE`, unless it is the end of an interval, where it is a symbol like the others.
fn wildcard(post: &Post<Interval>) -> Option<&Entry<Interval>> {
    post.entry(Symbol::DONT_CARE)
        .filter(|entry| entry.key().start() == Symbol::DONT_CARE)
}

/// The entry of the transducer `side` and that of the other one in the order of the transducers.
fn on_side<T>(side: usize, entry: T, other: T) -> [T; 2] {
    if side == 0 {
        [entry, other]
    } else {
        [other, entry]
    }
}
