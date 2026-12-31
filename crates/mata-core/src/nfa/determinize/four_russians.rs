//! The subset construction with the Four Russians speedup.
//!
//! The sets of states are bit vectors, and their transitions come from the [table](PostTable) of the posts of small
//! blocks. Symbols that lead to the same states everywhere are followed only once. The macrostates are numbered and
//! expanded in the order in which they are found.
//!
//! Most of the time goes to cache misses in the table of macrostates when it is large. So the sets of a post are hashed
//! first, which asks for their places in the table, and searched for after that. With the largest tables, the post of
//! the next macrostate is computed in between.

use std::mem;
use std::ops::ControlFlow;

use mata_types::collections::slices::{SliceTable, Slices};
use mata_types::ids::OptionalState;

use super::numbering::{Numbering, Permutation, Progress, states_with};
use super::post_table::PostTable;
use super::symbol_classes::{ClassId, SymbolClasses};
use super::{BlockSize, Discover, Macrostates, NUM_INITIAL, Pruner};
use crate::delta::Post;
use crate::nfa::chunk::{self, Chunk, Collector, push_state};
use crate::{Delta, LimitExceeded, Limits, Nfa, State, Symbol};

/// Collects the transitions of one state by classes and adds them to its post by symbols.
#[derive(Clone, Debug)]
struct Moves<'a> {
    classes: &'a SymbolClasses,
    pending: Vec<(ClassId, State)>,
    /// Memory for the transitions by symbols. It is empty between the calls.
    by_symbol: Vec<(Symbol, State)>,
    /// Memory for the target of each class. It has none between the calls.
    target_of: Vec<OptionalState>,
}

impl<'a> Moves<'a> {
    fn new(classes: &'a SymbolClasses) -> Moves<'a> {
        Moves {
            classes,
            pending: Vec::new(),
            by_symbol: Vec::new(),
            target_of: vec![OptionalState::NONE; classes.len()],
        }
    }

    /// Adds a transition. The classes come in increasing order.
    #[inline]
    fn push(&mut self, class: ClassId, target: State) {
        self.pending.push((class, target));
    }

    /// Moves the transitions to the end of the post of `source`, which gets one if it is the next state without one.
    #[inline]
    fn flush(&mut self, delta: &mut Delta, source: usize) {
        if source == delta.num_states() {
            delta.push(Post::new());
        }

        if !self.pending.is_empty() {
            self.append(delta, State::from_index(source));
            self.pending.clear();
        }
    }

    fn append(&mut self, delta: &mut Delta, source: State) {
        let classes = self.classes;

        if classes.are_singletons() {
            let moves = self
                .pending
                .iter()
                .map(|&(class, target)| (classes.representative(class), target));

            delta.append_moves(source, self.pending.len(), moves);

            return;
        }

        let num_symbols = self
            .pending
            .iter()
            .map(|&(class, _)| classes.members(class).len())
            .sum();

        if sort_cost(num_symbols) <= classes.num_symbols() {
            for &(class, target) in &self.pending {
                let symbols = classes.members(class);
                self.by_symbol
                    .extend(symbols.iter().map(|&symbol| (symbol, target)));
            }

            self.by_symbol.sort_unstable();
            delta.append_moves(source, num_symbols, self.by_symbol.drain(..));

            return;
        }

        // Look up the target of the class of every symbol.
        for &(class, target) in &self.pending {
            self.target_of[class] = target.into();
        }

        let target_of = self.target_of.as_slice();
        let moves = classes
            .iter()
            .filter_map(|(symbol, class)| Some((symbol, target_of[class].get()?)));

        delta.append_moves(source, num_symbols, moves);

        for &(class, _) in &self.pending {
            self.target_of[class] = OptionalState::NONE;
        }
    }
}

/// The deterministic automaton under construction. Its states have the numbers of their macrostates.
struct Dfa<'a> {
    nfa: Nfa,
    macrostates: SliceTable<Chunk>,
    /// The numbers of the states in the macrostates.
    numbering: Numbering<'a>,
    /// The transitions that are not in `nfa` yet.
    moves: Moves<'a>,
    discover: Option<Discover<'a>>,
}

impl<'a> Dfa<'a> {
    fn new(
        numbering: Numbering<'a>,
        classes: &'a SymbolClasses,
        discover: Option<Discover<'a>>,
    ) -> Dfa<'a> {
        let mut nfa = Nfa::with_states(1);
        nfa.initial.insert(0);

        Dfa {
            nfa,
            macrostates: SliceTable::new(),
            numbering,
            moves: Moves::new(classes),
            discover,
        }
    }

    /// Adds the state of a macrostate that has none yet.
    #[cold]
    fn add(&mut self, macrostate: &[Chunk], hash: u32) -> State {
        let state = State::from_index(self.macrostates.insert(macrostate, hash));

        if self.numbering.is_final(macrostate) {
            self.nfa.finals.insert(state);
        }

        state
    }

    /// Adds a transition from `source` to a new macrostate, and tells the caller about it.
    #[cold]
    fn enter(
        &mut self,
        source: usize,
        class: ClassId,
        macrostate: &[Chunk],
        hash: u32,
    ) -> ControlFlow<()> {
        let state = self.add(macrostate, hash);
        self.moves.push(class, state);

        if self.discover.is_some() {
            self.nfa.delta.allocate(self.macrostates.num_slices());
            self.flush(source);
        }

        self.report(state, macrostate)
    }

    /// Tells the caller about a new macrostate.
    fn report(&mut self, state: State, macrostate: &[Chunk]) -> ControlFlow<()> {
        match &mut self.discover {
            Some(discover) => discover(
                &mut self.nfa,
                state,
                &states_with(macrostate, self.numbering.states()),
            ),
            None => ControlFlow::Continue(()),
        }
    }

    #[inline]
    fn flush(&mut self, source: usize) {
        self.moves.flush(&mut self.nfa.delta, source);
    }
}

/// How the sets of a post are searched for in the table of macrostates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lookup {
    /// Each one as it comes, for small tables.
    Direct,
    /// After all of them are hashed.
    Batched,
    /// After those of the next macrostate are hashed too. For that they are copied, which pays when the table is larger
    /// than the caches.
    Pipelined,
}

impl Lookup {
    /// A larger table does not fit into the fast caches.
    const MAX_CACHED_BYTES: usize = 1 << 20;
    const MAX_DIRECT_PARTS: usize = 32;
    const MAX_COPIED_CHUNKS_PER_SET: usize = 8;

    /// The way for the next macrostate, after one with the given number of sets and of chunks in them.
    fn choose(
        macrostates: &SliceTable<Chunk>,
        posts: &PostTable<'_>,
        num_sets: usize,
        num_chunks: usize,
    ) -> Lookup {
        if macrostates.search_bytes() < Self::MAX_CACHED_BYTES {
            if posts.num_parts() <= Self::MAX_DIRECT_PARTS {
                Lookup::Direct
            } else {
                Lookup::Batched
            }
        } else if num_chunks <= Self::MAX_COPIED_CHUNKS_PER_SET * num_sets {
            Lookup::Pipelined
        } else {
            Lookup::Batched
        }
    }
}

/// The post of a macrostate, copied out of the table, and the hashes of its sets.
#[derive(Clone, Debug, Default)]
struct Successors {
    sets: Slices<Chunk>,
    classes: Vec<(ClassId, u32)>,
}

struct Construction<'a> {
    nfa: &'a Nfa,
    classes: &'a SymbolClasses,
    block_size: BlockSize,
    posts: PostTable<'a>,
    dfa: Dfa<'a>,
    lookup: Lookup,
    /// Memory for the hashes of a batched lookup.
    hashes: Vec<u32>,
    /// The successors for a pipelined lookup.
    current: Successors,
    next: Successors,
    renumber_at: usize,
}

impl<'a> Construction<'a> {
    /// The first number of macrostates for which better numbers are tried.
    const RENUMBER_AT: usize = 2048;
    /// How many times more macrostates there are at the next try.
    const RENUMBER_GROWTH: usize = 8;

    fn new(
        nfa: &'a Nfa,
        classes: &'a SymbolClasses,
        block_size: BlockSize,
        discover: Option<Discover<'a>>,
    ) -> Construction<'a> {
        Construction {
            nfa,
            classes,
            block_size,
            posts: PostTable::new(&nfa.delta, classes, nfa.num_states()),
            dfa: Dfa::new(Numbering::new(nfa), classes, discover),
            lookup: Lookup::Direct,
            hashes: Vec::new(),
            current: Successors::default(),
            next: Successors::default(),
            renumber_at: Self::RENUMBER_AT,
        }
    }

    fn run(mut self, limits: &Limits) -> Result<(Nfa, Macrostates), LimitExceeded> {
        let macrostate = initial_macrostate(self.nfa, &mut self.dfa.numbering);
        let hash = chunk::hash(&macrostate);
        let initial = self.dfa.add(&macrostate, hash);

        if self.nfa.delta.is_empty() || self.dfa.report(initial, &macrostate).is_break() {
            return Ok(self.finish());
        }

        let mut source = 0;
        // Whether the successors of `source` are known already.
        let mut is_prepared = false;

        while source < self.dfa.macrostates.num_slices() {
            limits.check_construction(self.dfa.macrostates.num_slices(), NUM_INITIAL)?;

            if self.dfa.macrostates.num_slices() >= self.renumber_at {
                self.renumber(source);
                is_prepared = false;
            }

            let step = if is_prepared || self.lookup == Lookup::Pipelined {
                if !is_prepared {
                    self.prepare(source);
                }

                mem::swap(&mut self.current, &mut self.next);
                is_prepared = self.lookup == Lookup::Pipelined
                    && source + 1 < self.dfa.macrostates.num_slices();

                if is_prepared {
                    self.prepare(source + 1);
                }

                self.expand_prepared(source)
            } else {
                self.expand(source)
            };

            if step.is_break() {
                break;
            }

            source += 1;
        }

        Ok(self.finish())
    }

    fn finish(self) -> (Nfa, Macrostates) {
        let macrostates = Macrostates::Numbers {
            sets: self.dfa.macrostates.into_slices(),
            states: self.dfa.numbering.into_states(),
        };

        (self.dfa.nfa, macrostates)
    }

    /// Adds the transitions of a macrostate.
    fn expand(&mut self, source: usize) -> ControlFlow<()> {
        self.update_block_size();

        let macrostate = self.dfa.macrostates.get(source);
        let post = self.posts.post(macrostate, &mut self.dfa.numbering);
        self.hashes.clear();

        if self.lookup == Lookup::Batched {
            for (_, targets) in post.iter() {
                let hash = chunk::hash(targets);
                self.dfa.macrostates.prefetch(hash);
                self.hashes.push(hash);
            }
        }

        let mut hashes = self.hashes.iter().copied();
        let mut num_chunks = 0;

        for (class, targets) in post.iter() {
            num_chunks += targets.len();
            let hash = hashes.next().unwrap_or_else(|| chunk::hash(targets));

            match self.dfa.macrostates.find(targets, hash) {
                Some(index) => self.dfa.moves.push(class, State::from_index(index)),
                None => self.dfa.enter(source, class, targets, hash)?,
            }
        }

        self.dfa.flush(source);
        let num_sets = post.len();
        self.lookup = Lookup::choose(&self.dfa.macrostates, &self.posts, num_sets, num_chunks);

        ControlFlow::Continue(())
    }

    /// Computes the successors of a macrostate ahead of their lookup.
    fn prepare(&mut self, source: usize) {
        self.update_block_size();
        self.next.sets.clear();
        self.next.classes.clear();

        let macrostate = self.dfa.macrostates.get(source);
        let post = self.posts.post(macrostate, &mut self.dfa.numbering);

        for (class, targets) in post.iter() {
            let hash = chunk::hash(targets);
            self.dfa.macrostates.prefetch(hash);
            self.next.sets.push(targets.iter().copied());
            self.next.classes.push((class, hash));
        }
    }

    /// Adds the transitions of a macrostate to the current successors.
    fn expand_prepared(&mut self, source: usize) -> ControlFlow<()> {
        let num_sets = self.current.sets.num_slices();
        let num_chunks = self.current.sets.num_items();
        self.lookup = Lookup::choose(&self.dfa.macrostates, &self.posts, num_sets, num_chunks);

        for (&(class, hash), targets) in self.current.classes.iter().zip(self.current.sets.iter()) {
            match self.dfa.macrostates.find(targets, hash) {
                Some(index) => self.dfa.moves.push(class, State::from_index(index)),
                None => self.dfa.enter(source, class, targets, hash)?,
            }
        }

        self.dfa.flush(source);

        ControlFlow::Continue(())
    }

    /// Follows the number of macrostates with the block size.
    #[inline]
    fn update_block_size(&mut self) {
        self.posts
            .set_block_size(self.block_size.after(self.dfa.macrostates.num_slices()));
    }

    /// Changes the numbers of the states if that makes the rest of the construction faster.
    #[cold]
    fn renumber(&mut self, num_expanded: usize) {
        let num_macrostates = self.dfa.macrostates.num_slices();
        self.renumber_at = if num_macrostates < Self::RENUMBER_AT * Self::RENUMBER_GROWTH {
            num_macrostates * Self::RENUMBER_GROWTH
        } else {
            usize::MAX
        };

        let posts = &self.dfa.nfa.delta.posts()[..num_expanded];
        let progress = Progress {
            macrostates: self.dfa.macrostates.slices(),
            num_expanded,
            num_moves: posts.iter().map(|post| post.len()).sum(),
            block_size: self.posts.block_size(),
            num_numbers: self.dfa.numbering.states().len(),
        };

        if let Some(permutation) = progress.better_numbers() {
            self.dfa.macrostates = renumbered(self.dfa.macrostates.slices(), &permutation);
            self.dfa.numbering.permute(permutation.order());
            self.posts = PostTable::new(&self.nfa.delta, self.classes, self.nfa.num_states());
        }
    }
}

/// Builds the DFA until `discover` stops the construction.
pub(super) fn determinize<'a>(
    nfa: &'a Nfa,
    classes: &'a SymbolClasses,
    block_size: BlockSize,
    limits: &Limits,
    discover: Option<Discover<'a>>,
) -> Result<(Nfa, Macrostates), LimitExceeded> {
    Construction::new(nfa, classes, block_size, discover).run(limits)
}

/// Builds the DFA from pruned macrostates.
///
/// The states keep their numbers, because the pruner knows only these.
pub(super) fn determinize_pruned(
    nfa: &Nfa,
    classes: &SymbolClasses,
    block_size: BlockSize,
    mut pruner: Option<&mut Pruner>,
    limits: &Limits,
) -> Result<(Nfa, Slices<Chunk>), LimitExceeded> {
    let mut dfa = Dfa::new(Numbering::identity(nfa), classes, None);
    let mut posts = PostTable::new(&nfa.delta, classes, nfa.num_states());

    let initial = initial_macrostate(nfa, &mut dfa.numbering);
    let initial = prune(&initial, pruner.as_deref_mut());
    dfa.add(initial, chunk::hash(initial));
    let mut source = 0;

    while source < dfa.macrostates.num_slices() {
        limits.check_construction(dfa.macrostates.num_slices(), NUM_INITIAL)?;
        posts.set_block_size(block_size.after(dfa.macrostates.num_slices()));
        let post = posts.post(dfa.macrostates.get(source), &mut dfa.numbering);

        for (class, targets) in post.iter() {
            let targets = prune(targets, pruner.as_deref_mut());
            let hash = chunk::hash(targets);

            let target = match dfa.macrostates.find(targets, hash) {
                Some(index) => State::from_index(index),
                None => dfa.add(targets, hash),
            };

            dfa.moves.push(class, target);
        }

        dfa.flush(source);
        source += 1;
    }

    Ok((dfa.nfa, dfa.macrostates.into_slices()))
}

#[inline]
fn prune<'a>(states: &'a [Chunk], pruner: Option<&'a mut Pruner>) -> &'a [Chunk] {
    match pruner {
        Some(pruner) => pruner.prune(states),
        None => states,
    }
}

fn initial_macrostate(nfa: &Nfa, numbering: &mut Numbering<'_>) -> Vec<Chunk> {
    let mut chunks = Vec::new();

    for &state in &nfa.initial.to_sorted() {
        push_state(&mut chunks, 0, numbering.number(state).index());
    }

    chunks
}

/// The same macrostates with new numbers of the states.
fn renumbered(macrostates: &Slices<Chunk>, permutation: &Permutation) -> SliceTable<Chunk> {
    let mut renumbered =
        SliceTable::with_capacity(macrostates.num_slices(), macrostates.num_items());
    let mut collector = Collector::new(permutation.order().len());
    let mut chunks = Vec::new();

    for macrostate in macrostates.iter() {
        for state in permutation.apply(macrostate) {
            collector.add(Chunk::of(state));
        }

        chunks.clear();
        collector.drain(|chunk| chunks.push(chunk));
        renumbered.insert(&chunks, chunk::hash(&chunks));
    }

    renumbered
}

/// The estimated number of steps to sort `len` items, which is compared to that of a scan.
#[inline]
pub(super) fn sort_cost(len: usize) -> usize {
    len * len.bit_width() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUM_SYMBOLS: u32 = 20;

    /// Symbols from 0 on, where those with the same remainder of the division by `num_classes` have the same
    /// transitions.
    fn classes(num_classes: u32) -> SymbolClasses {
        let mut delta = Delta::new();

        for symbol in 0..NUM_SYMBOLS {
            let target = State::from_index((symbol % num_classes) as usize);
            delta.insert(0, symbol, target);
        }

        SymbolClasses::new(&delta, None)
    }

    #[test]
    fn moves_by_symbols() {
        for num_classes in [1, 4, 10, NUM_SYMBOLS] {
            let classes = classes(num_classes);
            assert_eq!(classes.len(), num_classes as usize);
            let mut moves = Moves::new(&classes);
            let mut delta = Delta::new();

            // With only a few classes the symbols are sorted, and otherwise scanned.
            for source in 0..num_classes as usize {
                for class in source..classes.len() {
                    moves.push(ClassId::from(class), State::from_index(class + source));
                }

                moves.flush(&mut delta, source);
            }

            moves.flush(&mut delta, classes.len());
            assert_eq!(delta.num_states(), classes.len() + 1);

            for source in 0..num_classes {
                let expected = (0..NUM_SYMBOLS)
                    .filter(|symbol| symbol % num_classes >= source)
                    .map(|symbol| {
                        let target = State::from_index((symbol % num_classes + source) as usize);
                        (Symbol::new(symbol), target)
                    });

                assert!(
                    delta[State::from_index(source as usize)]
                        .moves()
                        .eq(expected)
                );
            }
        }
    }

    #[test]
    fn moves_in_parts() {
        let classes = classes(NUM_SYMBOLS);
        let mut moves = Moves::new(&classes);
        let mut delta = Delta::new();

        for class in 0..classes.len() {
            moves.push(ClassId::from(class), State::from_index(class));
            moves.flush(&mut delta, 0);
            assert_eq!(delta.num_transitions(), class + 1);
        }

        let successors = delta.posts()[0].successors().map(State::index);
        assert!(successors.eq(0..classes.len()));
    }
}
