//! How a composition on one common level of each transducer reads one of them.
//!
//! [`CutOperand`] divides jumps that read from the common level and from others, so that the composition never stops
//! inside of a jump. [`Reader`] finds out what a run can still read on the common level, so pairs of places that never
//! agree there are not built.

use std::borrow::Cow;

use crate::delta::{Entry, Post};
use crate::nft::{ReadAs, Transducer};
use crate::{Key, Level, State, Symbol};

/// A transducer without jumps that read from the common level and from others.
///
/// Its places are its states and its cuts. A cut divides such a jump next to the common level.
#[derive(Clone, Copy, Debug)]
pub(super) struct Operand<'a, K: Key> {
    pub(super) nft: &'a Transducer<K>,
    /// Places that are missing are on level 0.
    levels: &'a [Level],
    /// Nothing if there are no cuts.
    posts: Option<&'a [Cow<'a, Post<K>>]>,
}

impl<'a, K: Key> From<&'a Transducer<K>> for Operand<'a, K> {
    fn from(nft: &'a Transducer<K>) -> Operand<'a, K> {
        Operand {
            nft,
            levels: &nft.levels,
            posts: None,
        }
    }
}

impl<'a, K: Key> Operand<'a, K> {
    pub(super) fn num_places(self) -> usize {
        self.posts.map_or(self.nft.num_states(), <[_]>::len)
    }

    #[inline]
    pub(super) fn num_levels(self) -> usize {
        self.nft.levels.num_levels()
    }

    #[inline]
    pub(super) fn level(self, place: State) -> Level {
        self.levels.get(place.index()).copied().unwrap_or_default()
    }

    #[inline]
    pub(super) fn post(self, place: State) -> &'a Post<K> {
        match self.posts {
            Some(posts) => &posts[place],
            None => &self.nft.automaton.delta[place],
        }
    }

    /// The number of levels from which a transition from the level `source` to the level `target` reads.
    ///
    /// It is not for transitions that pass over a whole round.
    #[inline]
    pub(super) fn num_read(self, source: Level, target: Level) -> usize {
        self.nft.levels.end(target) - source.index()
    }

    /// Whether a transition whose label starts with `symbol`, between places on these levels, passes over a whole
    /// round.
    #[inline]
    pub(super) fn skips_round(self, source: Level, symbol: Symbol, target: Level) -> bool {
        symbol == Symbol::EPSILON
            && source == Level::ZERO
            && target == Level::ZERO
            && self.num_levels() > 1
    }

    /// The places on level 0 after a round that `place` passes over.
    #[inline]
    pub(super) fn after_skipped_round(self, place: State) -> impl Iterator<Item = State> + Clone {
        self.post(place)
            .epsilon_targets()
            .iter()
            .copied()
            .filter(move |&target| {
                self.skips_round(Level::ZERO, Symbol::EPSILON, self.level(target))
            })
    }
}

/// The transitions and the levels of the states of a transducer, and after them those of the cuts.
#[derive(Debug)]
pub(super) struct CutOperand<'a, K: Key> {
    nft: &'a Transducer<K>,
    levels: Vec<Level>,
    posts: Vec<Cow<'a, Post<K>>>,
}

impl CutOperand<'_, Symbol> {
    /// Adds a cut on `level` with a single entry.
    fn add(&mut self, level: Level, entry: Entry) -> State {
        let cut = State::from_index(self.levels.len());
        self.levels.push(level);
        self.posts.push(Cow::Owned(Post::from_entry(entry)));

        cut
    }
}

impl<'a, K: Key> From<&'a CutOperand<'a, K>> for Operand<'a, K> {
    fn from(operand: &'a CutOperand<'a, K>) -> Operand<'a, K> {
        Operand {
            nft: operand.nft,
            levels: &operand.levels,
            posts: Some(&operand.posts),
        }
    }
}

impl<'a> ReadAs<'a> {
    /// The transducer with cuts in the jumps that read from the common level and from others.
    ///
    /// The composition reads the common level with both transducers, and it copies jumps from the levels before and
    /// after it as they are. So a jump needs a cut on this level if it starts before, and one on the next level if
    /// it ends after that. The jumps of one entry share both.
    pub(super) fn with_cuts(self, common_level: Level) -> CutOperand<'a, Symbol> {
        let states = self.nft.states().map(|state| {
            let level = self.nft.levels.level(state);
            (level, &self.nft.automaton.delta[state])
        });

        let mut operand = CutOperand {
            nft: self.nft,
            levels: states.clone().map(|(level, _)| level).collect(),
            posts: states
                .clone()
                .map(|(_, post)| Cow::Borrowed(post))
                .collect(),
        };

        for (state, (level, post)) in self.nft.states().zip(states) {
            let mut moves = post.moves();

            if moves.any(|(symbol, target)| self.passes(common_level, level, symbol, target)) {
                let post = post
                    .iter()
                    .map(|entry| self.cut(&mut operand, common_level, level, entry))
                    .collect();

                operand.posts[state] = Cow::Owned(post);
            }
        }

        operand
    }

    /// Whether a transition from a state on `level` reads from the common level and from others, but not as a whole
    /// round of `EPSILON`.
    fn passes(self, common_level: Level, level: Level, symbol: Symbol, target: State) -> bool {
        let levels = &self.nft.levels;
        let end = levels.end(levels.level(target));

        let is_epsilon_round =
            symbol == Symbol::EPSILON && level == Level::ZERO && end == levels.num_levels();

        level <= common_level
            && end > common_level.index()
            && end > level.index() + 1
            && !is_epsilon_round
    }

    /// The entry of a state on `level` in which new cuts of `operand` replace the targets of the jumps that pass the
    /// common level.
    fn cut(
        self,
        operand: &mut CutOperand<'a, Symbol>,
        common_level: Level,
        level: Level,
        entry: &Entry,
    ) -> Entry {
        let levels = &self.nft.levels;
        let next = common_level.index() + 1;
        let later_symbol = self.mode.symbol_after(entry.key());
        let mut targets = Entry::new(entry.key());
        let mut at_common = Entry::new(later_symbol);
        let mut after_common = Entry::new(later_symbol);

        for &target in entry.targets() {
            if !self.passes(common_level, level, entry.key(), target) {
                targets.push(target);
            } else if levels.end(levels.level(target)) == next {
                at_common.push(target);
            } else {
                after_common.push(target);
            }
        }

        // The cuts are greater than all states, so the targets stay sorted.
        if !after_common.targets().is_empty() {
            let cut = operand.add(Level::from_index(next), after_common);

            if level == common_level {
                targets.push(cut);
            } else {
                at_common.push(cut);
            }
        }

        if !at_common.targets().is_empty() {
            targets.push(operand.add(common_level, at_common));
        }

        targets
    }
}

/// What the runs from a place can read on the common level before the round ends, nothing if they have passed it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ahead {
    /// A bit for each symbol but `EPSILON`, which other symbols share. `DONT_CARE` has all bits.
    symbols: u64,
    pub(super) has_epsilon: bool,
}

impl Ahead {
    const NOTHING: Ahead = Ahead {
        symbols: 0,
        has_epsilon: false,
    };

    /// Whether there is a symbol other than `EPSILON`.
    #[inline]
    pub(super) fn has_symbol(self) -> bool {
        self.symbols != 0
    }

    /// Whether both can read the same symbol other than `EPSILON`. It can be true if they cannot, but not the other way
    /// round.
    #[inline]
    pub(super) fn may_share_symbol(self, other: Ahead) -> bool {
        self.symbols & other.symbols != 0
    }

    fn or(self, other: Ahead) -> Ahead {
        Ahead {
            symbols: self.symbols | other.symbols,
            has_epsilon: self.has_epsilon | other.has_epsilon,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    Unknown,
    /// The places after it are on the stack.
    Open,
    WithoutEpsilon,
    WithEpsilon,
}

/// One of the two transducers with its common level and what is known to be ahead of its places.
//
// It finds this only when asked, so a composition that visits few places does not pay for the others.
#[derive(Debug)]
pub(super) struct Reader<'a, K: Key> {
    pub(super) operand: Operand<'a, K>,
    pub(super) common_level: Level,
    progress: Vec<Progress>,
    /// The bits of [`Ahead`].
    symbols: Vec<u64>,
    stack: Vec<State>,
}

impl<'a, K: Key> Reader<'a, K> {
    pub(super) fn new(operand: Operand<'a, K>, common_level: Level) -> Reader<'a, K> {
        Reader {
            operand,
            common_level,
            progress: vec![Progress::Unknown; operand.num_places()],
            symbols: vec![0; operand.num_places()],
            stack: Vec::new(),
        }
    }

    /// The number of levels before the common one.
    #[inline]
    pub(super) fn num_before(&self) -> usize {
        self.common_level.index()
    }

    /// The number of levels after the common one.
    #[inline]
    pub(super) fn num_after(&self) -> usize {
        self.operand.num_levels() - self.common_level.index() - 1
    }

    /// Whether this transducer may read a round while the other one stays in its state.
    pub(super) fn can_go_alone(&self) -> bool {
        let has_epsilon = |post: &Post<K>| !post.epsilon_targets().is_empty();

        // The cuts have only the symbols of the states.
        self.operand.num_levels() == 1
            || self
                .operand
                .nft
                .automaton
                .delta
                .posts()
                .iter()
                .any(has_epsilon)
    }

    #[inline]
    pub(super) fn ahead(&mut self, place: State) -> Ahead {
        if self.progress[place] == Progress::Unknown {
            self.explore(place);
        }

        self.known(place)
    }

    #[inline]
    fn known(&self, place: State) -> Ahead {
        Ahead {
            symbols: self.symbols[place],
            has_epsilon: self.progress[place] == Progress::WithEpsilon,
        }
    }

    /// Visits the places up to the common level depth-first.
    #[cold]
    fn explore(&mut self, root: State) {
        self.stack.push(root);

        while let Some(place) = self.stack.pop() {
            let level = self.operand.level(place);

            let ahead = match self.progress[place] {
                // It was on the stack several times.
                Progress::WithoutEpsilon | Progress::WithEpsilon => continue,
                Progress::Open => self
                    .next_places(place)
                    .map(|next| self.known(next))
                    .fold(Ahead::NOTHING, Ahead::or),
                Progress::Unknown if level < self.common_level => {
                    self.progress[place] = Progress::Open;
                    self.stack.push(place);
                    let next_places = self.next_places(place);
                    self.stack.extend(next_places);

                    continue;
                }
                Progress::Unknown if level == self.common_level => self.read_at(place),
                Progress::Unknown => Ahead::NOTHING,
            };

            self.symbols[place] = ahead.symbols;

            self.progress[place] = if ahead.has_epsilon {
                Progress::WithEpsilon
            } else {
                Progress::WithoutEpsilon
            };
        }
    }

    /// The places that the transitions of `place`, which is before the common level, enter in the same round.
    fn next_places(&self, place: State) -> impl Iterator<Item = State> + use<'a, K> {
        let operand = self.operand;

        operand
            .post(place)
            .successors()
            .filter(move |&next| operand.level(next) != Level::ZERO)
    }

    /// What the transitions of `place` read, which is on the common level.
    fn read_at(&self, place: State) -> Ahead {
        let post = self.operand.post(place);
        let level = self.operand.level(place);

        let has_epsilon = post.epsilon_targets().iter().any(|&target| {
            !self
                .operand
                .skips_round(level, Symbol::EPSILON, self.operand.level(target))
        });

        let symbols = post
            .iter()
            .fold(0, |symbols, entry| symbols | signature(entry.key()));

        Ahead {
            symbols,
            has_epsilon,
        }
    }
}

/// A set of bits that two keys share if both can read the same symbol, apart from `EPSILON`, which has none.
pub(super) fn signature(key: impl Key) -> u64 {
    let (first, last) = (key.first_symbol(), key.last_symbol());

    if first == Symbol::EPSILON {
        return 0;
    }

    // So many symbols are likely to have all bits.
    if last == Symbol::DONT_CARE || last.value() - first.value() >= u64::BITS {
        return !0;
    }

    (first.value()..=last.value()).fold(0, |bits, symbol| {
        // The factor spreads symbols that are close to each other.
        bits | 1 << (u64::from(symbol).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58)
    })
}
