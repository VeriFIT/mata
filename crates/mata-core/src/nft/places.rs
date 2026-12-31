//! The places of a transducer, which are its states and the positions inside its jumps.
//!
//! [Unwinding](Nft::unwind_jumps) adds a path for every jump. A search for words needs no path. A cursor for the target
//! of the jump and for the symbol that the jump reads from its later levels says the same, when the level is known. It
//! is shared by all jumps with this target and this symbol, whatever their length is.

use std::borrow::Cow;

use super::{DontCare, Levels, Nft, ReadAs};
use crate::delta::{Entry, Post, SetLookup, StateUnion};
use crate::{Delta, Level, State, Symbol};

/// A set with this many transitions for each symbol is not searched for the symbols that it reads.
const MIN_PER_SYMBOL: usize = 3;

/// A transducer with numbers for its places.
///
/// The numbers of the cursors follow those of the states. A set of places is a sorted slice of them, and all of its
/// places are on one level.
#[derive(Clone, Debug)]
pub(super) struct Places<'a> {
    /// The transducer without transitions that read `DONT_CARE` if this stands for no letter.
    nft: Cow<'a, Nft>,
    num_states: usize,
    /// The transitions of the states, where a jump leads to its cursor, if there are jumps.
    delta: Option<Delta>,
    /// The symbols that `DONT_CARE` stands for, sorted. Without them, it is a symbol like any other.
    letters: Option<Vec<Symbol>>,
    /// The target and the symbol of each cursor, sorted.
    cursors: Vec<(State, Symbol)>,
}

impl<'a> Places<'a> {
    pub(super) fn new(nft: ReadAs<'a>, dont_care: DontCare<'_>) -> Places<'a> {
        let mode = nft.mode;
        let letters = dont_care.letters();

        let nft = match letters.as_deref() {
            Some([]) => Cow::Owned(nft.without_dont_care()),
            _ => Cow::Borrowed(nft.nft),
        };

        let mut cursors = Vec::new();

        for (source, post) in nft.automaton.delta.posts().iter().enumerate() {
            let level = nft.levels.level(State::from_index(source));

            for (symbol, target) in post.moves() {
                if !nft.levels.are_adjacent(level, nft.levels.level(target)) {
                    cursors.push((target, mode.symbol_after(symbol)));
                }
            }
        }

        cursors.sort_unstable();
        cursors.dedup();

        Places {
            num_states: nft.num_states(),
            delta: (!cursors.is_empty()).then(|| nft.read_as(mode).delta_with_cursors(&cursors)),
            nft,
            letters,
            cursors,
        }
    }

    #[inline]
    pub(super) fn nft(&self) -> &Nft {
        &self.nft
    }

    /// The transitions of the states to the places on the next level.
    #[inline]
    fn delta(&self) -> &Delta {
        self.delta.as_ref().unwrap_or(&self.nft.automaton.delta)
    }

    /// The transitions of a place on `level` to the places on the next one.
    #[inline]
    pub(super) fn post(&self, place: State, level: Level) -> Cow<'_, Post> {
        match self.cursor(place) {
            None => Cow::Borrowed(&self.delta()[place]),
            Some((target, symbol)) => {
                let after = self.advance(place, target, self.levels().after(level));
                Cow::Owned(Post::from_entry(Entry::with_target(symbol, after)))
            }
        }
    }

    #[inline]
    pub(super) fn levels(&self) -> &Levels {
        &self.nft.levels
    }

    /// The target and the symbol of a cursor, or nothing for a state.
    #[inline]
    pub(super) fn cursor(&self, place: State) -> Option<(State, Symbol)> {
        place
            .index()
            .checked_sub(self.num_states)
            .map(|cursor| self.cursors[cursor])
    }

    /// The states and the cursors of a set.
    #[inline]
    fn split<'s>(&self, set: &'s [State]) -> (&'s [State], &'s [State]) {
        if self.cursors.is_empty() {
            return (set, &[]);
        }

        set.split_at(set.partition_point(|place| place.index() < self.num_states))
    }

    /// Whether transitions under `symbol` read any of the letters.
    #[inline]
    pub(super) fn reads_any(&self, symbol: Symbol) -> bool {
        symbol == Symbol::DONT_CARE && self.letters.is_some()
    }

    /// The symbols that `DONT_CARE` stands for, none if it is a symbol like any other.
    #[inline]
    pub(super) fn letters(&self) -> &[Symbol] {
        self.letters.as_deref().unwrap_or_default()
    }

    /// All symbols of transitions, sorted, without one that reads any letter.
    pub(super) fn used_symbols(&self) -> Vec<Symbol> {
        let used = self.delta().used_keys().iter().copied();
        let later = self.cursors.iter().map(|&(_, symbol)| symbol);

        let mut symbols = used
            .chain(later)
            .filter(|&symbol| !self.reads_any(symbol))
            .collect::<Vec<_>>();

        symbols.sort_unstable();
        symbols.dedup();

        symbols
    }

    #[inline]
    pub(super) fn is_letter(&self, symbol: Symbol) -> bool {
        self.letters().binary_search(&symbol).is_ok()
    }

    /// The place on `level` after `cursor`, which leads to `target`, was on the level before.
    #[inline]
    fn advance(&self, cursor: State, target: State, level: Level) -> State {
        if self.nft.levels.level(target) == level {
            target
        } else {
            cursor
        }
    }

    /// The first level after `level` on which a set can do anything but follow its cursors.
    pub(super) fn next_event(&self, set: &[State], level: Level) -> Level {
        let levels = &self.nft.levels;

        match self.split(set) {
            ([], cursors) => cursors
                .iter()
                .filter_map(|&cursor| self.cursor(cursor))
                .map(|(target, _)| levels.level(target))
                .min_by_key(|&level| levels.end(level))
                .unwrap_or_default(),
            _ => levels.after(level),
        }
    }

    /// The set on `level` after the cursors of `set` whose symbol `is_read`, where none has passed its target before.
    pub(super) fn follow(
        &self,
        set: &[State],
        level: Level,
        is_read: impl Fn(Symbol) -> bool,
    ) -> Vec<State> {
        let mut reached = set
            .iter()
            .filter_map(|&place| {
                self.cursor(place)
                    .map(|(target, symbol)| (place, target, symbol))
            })
            .filter(|&(_, _, symbol)| is_read(symbol))
            .map(|(cursor, target, _)| self.advance(cursor, target, level))
            .collect::<Vec<_>>();

        reached.sort_unstable();
        reached.dedup();

        reached
    }

    /// Whether a set has a final state.
    pub(super) fn is_accepting(&self, set: &[State]) -> bool {
        self.nft.automaton.is_accepting(set)
    }
}

/// Leads a set of places to the sets on the next level.
pub(super) struct Walk<'p> {
    places: &'p Places<'p>,
    /// The transitions of the states of the places.
    delta: &'p Delta,
    lookup: SetLookup<'p>,
    successors: StateUnion,
    /// The set.
    set: Vec<State>,
    /// The level after that of the set.
    level: Level,
    /// The symbols of the cursors in the set and the places after them, sorted, without those that read any letter.
    cursors: Vec<(Symbol, State)>,
    /// The places of `cursors`.
    after_cursors: Vec<State>,
    /// The number of `cursors` whose symbol is below the last one.
    num_passed: usize,
    /// The places after transitions that read any letter.
    after_any: Vec<State>,
}

impl<'p> Walk<'p> {
    pub(super) fn new(places: &'p Places<'p>) -> Walk<'p> {
        let delta = places.delta();

        Walk {
            places,
            delta,
            lookup: SetLookup::new(delta),
            successors: StateUnion::new(),
            set: Vec::new(),
            level: Level::ZERO,
            cursors: Vec::new(),
            after_cursors: Vec::new(),
            num_passed: 0,
            after_any: Vec::new(),
        }
    }

    /// Starts to look symbols up for a set on `level` instead of the last one.
    pub(super) fn start(&mut self, set: &[State], level: Level) {
        let places = self.places;
        self.level = places.levels().after(level);
        self.set.clear();
        self.set.extend_from_slice(set);
        self.cursors.clear();
        self.after_any.clear();
        let (states, cursors) = places.split(set);

        if places.letters.is_some() {
            for &state in states {
                let targets = self.delta[state].targets(Symbol::DONT_CARE);
                self.after_any.extend_from_slice(targets);
            }
        }

        for &cursor in cursors {
            let (target, symbol) = places
                .cursor(cursor)
                .expect("the cursors of a set come after its states");

            let after = places.advance(cursor, target, self.level);

            if places.reads_any(symbol) {
                self.after_any.push(after);
            } else {
                self.cursors.push((symbol, after));
            }
        }

        let after_any = self.successors.collect(self.after_any.drain(..));
        self.after_any.extend_from_slice(after_any);

        self.cursors.sort_unstable();
        self.after_cursors.clear();
        self.after_cursors
            .extend(self.cursors.iter().map(|&(_, after)| after));

        self.restart();
    }

    /// Starts to look symbols up for the same set once more.
    #[inline]
    pub(super) fn restart(&mut self) {
        self.lookup.start(self.places.split(&self.set).0);
        self.num_passed = 0;
    }

    /// The level on which the results are.
    #[inline]
    pub(super) fn level(&self) -> Level {
        self.level
    }

    /// The places after transitions that read any letter.
    pub(super) fn after_any(&mut self) -> &mut Vec<State> {
        &mut self.after_any
    }

    /// Collects the symbols under which some place of the set has a transition itself, sorted.
    ///
    /// If the set has many transitions for each of the `used` ones, which are the [used symbols](Places::used_symbols),
    /// it collects all of them. The set most likely reads them all, and nothing has to be sorted.
    pub(super) fn collect_symbols(&self, used: &[Symbol], symbols: &mut Vec<Symbol>) {
        let places = self.places;
        let (states, cursors) = places.split(&self.set);
        let posts = states.iter().map(|&state| &self.delta[state]);
        let num_entries = posts.clone().map(|post| post.len()).sum::<usize>();
        symbols.clear();

        if num_entries + cursors.len() >= MIN_PER_SYMBOL * used.len() {
            symbols.extend_from_slice(used);
            return;
        }

        let read = posts.flatten().map(Entry::key);
        symbols.extend(read.filter(|&symbol| !places.reads_any(symbol)));
        symbols.extend(self.cursors.iter().map(|&(symbol, _)| symbol));
        symbols.sort_unstable();
        symbols.dedup();
    }

    /// Whether some place has a transition under `symbol` itself. It is above the symbols of all calls since the start.
    pub(super) fn has(&mut self, symbol: Symbol) -> bool {
        self.pass_cursors_below(symbol);

        self.cursors
            .get(self.num_passed)
            .is_some_and(|&(other, _)| other == symbol)
            || self
                .lookup
                .entries(symbol)
                .iter()
                .any(|entry| !entry.targets().is_empty())
    }

    /// The places after `symbol`, sorted. It is above the symbols of all calls since the start.
    ///
    /// The caller may change them, they are lost with the next call.
    #[inline]
    pub(super) fn after(&mut self, symbol: Symbol) -> &mut Vec<State> {
        self.pass_cursors_below(symbol);
        let entries = self.lookup.entries(symbol);

        let num_cursors =
            self.cursors[self.num_passed..].partition_point(|&(other, _)| other == symbol);

        let after_cursors = &self.after_cursors[self.num_passed..][..num_cursors];

        let after_any = if self.places.is_letter(symbol) {
            self.after_any.as_slice()
        } else {
            &[]
        };

        if after_cursors.is_empty() && after_any.is_empty() {
            return self
                .successors
                .unite_mut(entries.iter().map(|entry| entry.targets()));
        }

        let num_entries = entries.len();
        let sets = (0..num_entries + 2).map(|index| match index.checked_sub(num_entries) {
            None => entries[index].targets(),
            Some(0) => after_cursors,
            Some(_) => after_any,
        });

        self.successors.unite_mut(sets)
    }

    #[inline]
    fn pass_cursors_below(&mut self, symbol: Symbol) {
        self.num_passed +=
            self.cursors[self.num_passed..].partition_point(|&(other, _)| other < symbol);
    }
}

impl ReadAs<'_> {
    /// The transitions, where those that jump lead to `cursors`, which are numbered after the states.
    fn delta_with_cursors(self, cursors: &[(State, Symbol)]) -> Delta {
        let ReadAs { nft, mode } = self;
        let mut moves = Vec::new();

        let posts = nft.automaton.delta.posts().iter().enumerate();
        let posts = posts.map(|(source, post)| {
            let level = nft.levels.level(State::from_index(source));
            let is_jump = |target: State| !nft.levels.are_adjacent(level, nft.levels.level(target));

            if !post.successors().any(is_jump) {
                return post.clone();
            }

            moves.clear();
            moves.extend(post.moves().map(|(symbol, target)| {
                if !is_jump(target) {
                    return (symbol, target);
                }

                let cursor = cursors
                    .binary_search(&(target, mode.symbol_after(symbol)))
                    .expect("every jump has a cursor");

                (symbol, State::from_index(nft.num_states() + cursor))
            }));

            moves.sort_unstable();

            Post::from_sorted_moves(&moves)
        });

        Delta::from_posts(posts.collect())
    }

    /// The same transducer without the transitions that read `DONT_CARE` from some level.
    fn without_dont_care(self) -> Nft {
        let ReadAs { nft, mode } = self;
        let posts = nft.automaton.delta.posts().iter().enumerate();
        let posts = posts.map(|(source, post)| {
            let level = nft.levels.level(State::from_index(source));
            let is_read = |symbol, target| {
                symbol != Symbol::DONT_CARE
                    && (mode.symbol_after(symbol) != Symbol::DONT_CARE
                        || nft.levels.are_adjacent(level, nft.levels.level(target)))
            };

            let moves = post
                .moves()
                .filter(|&(symbol, target)| is_read(symbol, target))
                .collect::<Vec<_>>();

            Post::from_sorted_moves(&moves)
        });

        let delta = Delta::from_posts(posts.collect());

        nft.with_automaton(nft.automaton.with_delta(delta))
    }
}
