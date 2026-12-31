//! Transducers that replace the matches of a pattern in words.
//!
//! The pattern is a word or a regular language. A transducer rewrites a single word or all words of an automaton at
//! once, and it can be composed with others, so that a chain of replacements is one transducer.
//!
//! ```
//! use mata_core::nft::Chain;
//! use mata_regex::RegexProgram;
//! use mata_strings::replace::{ReplaceMode, Replacer};
//!
//! let replacer = Replacer::new('a'..='z', ReplaceMode::All);
//!
//! // Every ab becomes c.
//! let nft = replacer.replace(b"ab", b"c")?;
//! let output = Chain::new([&nft])?.apply(b"xabab")?;
//! assert!(output.accepts(b"xcc"));
//!
//! // Where both a and ab start, the shorter one is the match, so every b stays.
//! let program = "a|ab".parse::<RegexProgram>()?;
//! let nft = replacer.replace(&program, b"c")?;
//! let output = Chain::new([&nft])?.apply(b"xaabb")?;
//! assert!(output.accepts(b"xccbb"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! What counts as a match is the same as for `str.replace_all` and the similar functions of the SMT-LIB theory of
//! strings.
//!
//! # Construction
//!
//! The transducer for a word keeps the longest prefix of the word that ends the input read so far, like the algorithm
//! of Knuth, Morris and Pratt, and writes a symbol once it cannot be a part of a match.
//!
//! For a language, one automaton knows the places where a match starts, and another one accepts the matches. The first
//! one comes from a deterministic automaton that reads the reversed input. The transducer copies the input up to such a
//! place. From there on it reads the shortest match and writes the replacement.

use std::borrow::Cow;
use std::mem;

use mata_core::delta::Entry;
use mata_core::nfa::{Determinization, Epsilon, MinimizationOptions};
use mata_core::nft::{JumpMode, Levels};
use mata_core::{
    Automaton, Interval, IntervalNft, IntervalSet, Key, Level, Limits, Nft, SparseSet, State,
    Symbol, Transducer, Word,
};
use mata_regex::RegexProgram;
use mata_types::collections::slices::SliceTable;
use rustc_hash::FxHashMap;
use thiserror::Error;

/// Which matches are replaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReplaceMode {
    /// Only the first one.
    Single,
    /// All of them, from left to right. The next match starts after the end of the last one. This is the default.
    #[default]
    All,
}

/// What is replaced.
#[derive(Clone, Debug)]
pub enum Pattern<'a, K: Key = Symbol> {
    /// A symbol of the alphabet.
    Symbol(Symbol),
    /// A word. The empty one is found only in the mode [`Single`](ReplaceMode::Single), at the start.
    Word(Cow<'a, [Symbol]>),
    /// The words of a language. Of those that start at the same place, the shortest one is a match.
    ///
    /// The empty word is a match only in the mode [`Single`](ReplaceMode::Single). Transitions under
    /// [`EPSILON`](Symbol::EPSILON) read nothing.
    Language(Cow<'a, Automaton<K>>),
}

impl<K: Key> From<Symbol> for Pattern<'_, K> {
    fn from(symbol: Symbol) -> Self {
        Pattern::Symbol(symbol)
    }
}

impl<K: Key> From<u32> for Pattern<'_, K> {
    fn from(symbol: u32) -> Self {
        Pattern::Symbol(symbol.into())
    }
}

impl<K: Key> From<u8> for Pattern<'_, K> {
    fn from(byte: u8) -> Self {
        Pattern::Symbol(byte.into())
    }
}

impl<K: Key> From<char> for Pattern<'_, K> {
    fn from(char: char) -> Self {
        Pattern::Symbol(char.into())
    }
}

impl<'a, K: Key> From<&'a [Symbol]> for Pattern<'a, K> {
    fn from(word: &'a [Symbol]) -> Pattern<'a, K> {
        Pattern::Word(word.into())
    }
}

impl<'a, K: Key, const N: usize> From<&'a [Symbol; N]> for Pattern<'a, K> {
    fn from(word: &'a [Symbol; N]) -> Pattern<'a, K> {
        Pattern::Word(word.into())
    }
}

impl<'a, K: Key> From<&'a Word> for Pattern<'a, K> {
    fn from(word: &'a Word) -> Pattern<'a, K> {
        Pattern::Word(word.into())
    }
}

/// The word of the bytes.
impl<K: Key> From<&[u8]> for Pattern<'_, K> {
    fn from(bytes: &[u8]) -> Self {
        Pattern::Word(bytes.iter().map(Symbol::from).collect())
    }
}

/// The word of the bytes, such as `b"ab"`.
impl<K: Key, const N: usize> From<&[u8; N]> for Pattern<'_, K> {
    fn from(bytes: &[u8; N]) -> Self {
        Pattern::from(bytes.as_slice())
    }
}

impl<K: Key> From<Automaton<K>> for Pattern<'_, K> {
    fn from(language: Automaton<K>) -> Self {
        Pattern::Language(Cow::Owned(language))
    }
}

impl<'a, K: Key> From<&'a Automaton<K>> for Pattern<'a, K> {
    fn from(language: &'a Automaton<K>) -> Pattern<'a, K> {
        Pattern::Language(Cow::Borrowed(language))
    }
}

/// The words that the regular expression matches as a whole.
impl From<&RegexProgram> for Pattern<'_> {
    fn from(program: &RegexProgram) -> Self {
        Pattern::Language(Cow::Owned(program.to_nfa(Symbol::EPSILON)))
    }
}

/// Error of replacing a symbol that is not in the alphabet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("Alphabet does not contain symbol being replaced.")]
pub struct NotInAlphabet {
    /// The symbol.
    pub symbol: Symbol,
}

/// The keys of the automata and transducers for replacements, which are symbols and intervals.
trait ReplaceKey: Key {
    /// How the transducers copy symbols, which is a jump if they can have any.
    const JUMP_MODE: JumpMode;

    /// The keys for all symbols of this one but `symbol`.
    fn without(self, symbol: Symbol) -> impl Iterator<Item = Self>;
}

impl ReplaceKey for Symbol {
    const JUMP_MODE: JumpMode = JumpMode::NoJump;

    fn without(self, symbol: Symbol) -> impl Iterator<Item = Symbol> {
        Some(self).filter(|&other| other != symbol).into_iter()
    }
}

impl ReplaceKey for Interval {
    const JUMP_MODE: JumpMode = JumpMode::RepeatSymbol;

    fn without(self, symbol: Symbol) -> impl Iterator<Item = Interval> {
        self.below(symbol).into_iter().chain(self.above(symbol))
    }
}

/// An unfinished transducer with two tapes.
struct Draft<K: ReplaceKey> {
    nft: Transducer<K>,
    /// The states that write one symbol or nothing, by this and the number of the set of states after them. All rounds
    /// share them.
    writers: FxHashMap<(K, usize), State>,
    /// The sorted sets of states that come after these.
    targets: SliceTable<State>,
}

impl<K: ReplaceKey> Draft<K> {
    fn new() -> Draft<K> {
        Draft {
            nft: Transducer::new(Automaton::new(), Levels::empty(2)).expect("there are two levels"),
            writers: FxHashMap::default(),
            targets: SliceTable::new(),
        }
    }

    fn automaton(&mut self) -> &mut Automaton<K> {
        self.nft.automaton_mut()
    }

    /// A copy of the transducer without useless states, which has no spare memory as the draft has.
    fn finish(&self) -> Transducer<K> {
        let automaton = self.nft.automaton();
        let (useful, renaming) = automaton.trimmed_between(&automaton.initial, &automaton.finals);

        self.nft.with_part(useful, renaming.representatives())
    }

    fn add_state(&mut self) -> State {
        self.nft.push_state(Level::ZERO)
    }

    fn insert(&mut self, source: State, key: K, target: State) {
        self.automaton().delta.insert(source, key, target);
    }

    /// Adds loops to `state` that copy the symbols of all `keys`.
    fn copy_all(&mut self, state: State, keys: &[K]) {
        self.nft
            .insert_identity_as(state, keys, K::JUMP_MODE, &Limits::NONE)
            .expect("the transducer has the state");
    }

    /// Adds transitions that copy a symbol of `key` on the way to all of the sorted `targets`.
    fn copy(&mut self, source: State, key: K, targets: &[State]) {
        if K::JUMP_MODE == JumpMode::NoJump {
            let writer = self.shared_writer(key, targets);
            self.insert(source, key, writer);
        } else {
            let entry = Entry::from_sorted(key, targets);
            self.automaton().delta.insert_entry(source, entry);
        }
    }

    /// Adds a round that reads a symbol of `key` and writes `word`.
    fn translate(&mut self, source: State, key: K, word: &[Symbol], target: State) {
        let writer = self.writer(word, target);
        self.insert(source, key, writer);
    }

    /// A state on level 1 that writes `word` on the way to `target`.
    fn writer(&mut self, word: &[Symbol], target: State) -> State {
        match word {
            [] => self.shared_writer(Symbol::EPSILON.into(), &[target]),
            &[symbol] => self.shared_writer(symbol.into(), &[target]),
            _ => {
                let writer = self.nft.push_state(Level::new(1));
                self.nft
                    .insert_path(writer, translation(word).skip(1), &[target]);

                writer
            }
        }
    }

    /// The state on level 1 that writes a symbol of `key` on the way to all of the sorted `targets`.
    fn shared_writer(&mut self, key: K, targets: &[State]) -> State {
        let (set, _) = self.targets.find_or_insert(targets);

        *self.writers.entry((key, set)).or_insert_with(|| {
            let writer = self.nft.push_state(Level::new(1));
            let entry = Entry::from_sorted(key, targets);
            self.nft.automaton_mut().delta.insert_entry(writer, entry);

            writer
        })
    }
}

/// Makes the transducer that replaces matches in the words over an alphabet.
struct Construction<'a, K> {
    /// Sorted, each symbol once.
    alphabet: &'a [K],
    mode: ReplaceMode,
    replacement: &'a [Symbol],
}

impl<'a, K: ReplaceKey> Construction<'a, K> {
    fn new(alphabet: &'a [K], mode: ReplaceMode, replacement: &'a [Symbol]) -> Construction<'a, K> {
        Construction {
            alphabet,
            mode,
            replacement,
        }
    }

    fn replace(self, pattern: Pattern<'_, K>) -> Result<Transducer<K>, NotInAlphabet> {
        match pattern {
            Pattern::Symbol(symbol) if !self.has_symbol(symbol) => Err(NotInAlphabet { symbol }),
            Pattern::Symbol(symbol) => Ok(self.replace_word(&[symbol])),
            Pattern::Word(word) => Ok(self.replace_word(&word)),
            Pattern::Language(language) => Ok(self.replace_language(language)),
        }
    }

    fn has_symbol(&self, symbol: Symbol) -> bool {
        let index = self
            .alphabet
            .partition_point(|key| key.last_symbol() < symbol);

        self.alphabet
            .get(index)
            .is_some_and(|key| key.first_symbol() <= symbol)
    }

    /// The transducer that replaces nothing.
    fn identity(&self) -> Transducer<K> {
        let mut draft = Draft::new();
        let start = draft.add_state();
        draft.automaton().initial.insert(start);
        draft.automaton().finals.insert(start);
        draft.copy_all(start, self.alphabet);

        draft.nft
    }

    fn replace_word(&self, word: &[Symbol]) -> Transducer<K> {
        let has_no_match = word.iter().any(|&symbol| !self.has_symbol(symbol));

        if has_no_match || word.is_empty() && self.mode == ReplaceMode::All {
            return self.identity();
        }

        // The state `i` has read the first `i` symbols of a possible match and not written them yet.
        let mut draft = Draft::new();
        let start = draft.add_state();

        for _ in 1..word.len() {
            draft.add_state();
        }

        draft.automaton().initial.insert(start);

        let after_match = match self.mode {
            ReplaceMode::All => start,
            ReplaceMode::Single => {
                let rest = draft.add_state();
                draft.automaton().finals.insert(rest);
                draft.copy_all(rest, self.alphabet);

                rest
            }
        };

        let nothing = K::from(Symbol::EPSILON);

        let Some(&first) = word.first() else {
            draft.translate(start, nothing, self.replacement, after_match);
            return draft.nft;
        };

        draft.automaton().finals.insert(start);

        // The first symbol always starts a possible match, so no state copies it.
        let others = self.alphabet.iter().flat_map(|key| key.without(first));
        draft.copy_all(start, &others.collect::<Vec<_>>());

        let mut symbols = word.to_vec();
        symbols.sort_unstable();
        symbols.dedup();

        let kept = kept_after(word, &symbols);

        for num_read in 0..word.len() {
            let source = State::from_index(num_read);
            let kept = &kept[num_read * symbols.len()..];
            let kept = symbols
                .iter()
                .zip(kept)
                .filter(|(_, num_kept)| **num_kept > 0);

            if num_read > 0 {
                // The input can end here, and no other symbol goes on with a match.
                let after_read = draft.add_state();
                draft.automaton().finals.insert(after_read);
                draft.translate(source, nothing, &word[..num_read], after_read);

                let mut copies = draft.automaton().delta[start].clone();

                for (&symbol, _) in kept.clone() {
                    copies.take(symbol);
                }

                *draft.automaton().delta.post_mut(after_read) = copies;
            }

            for (&symbol, &num_kept) in kept {
                if num_kept == word.len() {
                    draft.translate(source, symbol.into(), self.replacement, after_match);
                } else {
                    let written = &word[..num_read + 1 - num_kept];
                    draft.translate(source, symbol.into(), written, State::from_index(num_kept));
                }
            }
        }

        draft.nft
    }

    fn replace_language(&self, language: Cow<'_, Automaton<K>>) -> Transducer<K> {
        let matches = self.shortest_matches(language);

        if matches.finals.is_empty() {
            self.identity()
        } else {
            Search::new(self, &matches, &self.match_starts(&matches)).run()
        }
    }

    /// The minimal automaton for the words of `language` over the alphabet that can be matches and have no shorter one
    /// as a prefix.
    fn shortest_matches(&self, language: Cow<'_, Automaton<K>>) -> Automaton<K> {
        let mut dfa = language.into_owned();
        dfa.remove_epsilon(Symbol::EPSILON);

        if !dfa.is_deterministic() {
            dfa = determinized(&dfa, None);
        }

        let has_empty_word = dfa.initial.iter().any(|&state| dfa.finals.contains(state));

        if has_empty_word && self.mode == ReplaceMode::All {
            // The empty word is no match.
            let initial = dfa.add_unified_initial();
            dfa.finals.remove(initial);
        }

        let all_words = Automaton::universal(self.alphabet.iter().copied());

        let mut matches = dfa.intersection_with(&all_words, Epsilon::Symbol).automaton;

        matches.stop_at_finals();

        matches.minimize_with(MinimizationOptions {
            epsilon: Epsilon::Symbol,
            ..MinimizationOptions::default()
        })
    }

    /// The automaton that reads all words over the alphabet and finds the starts of all matches.
    ///
    /// It accepts a word if there is exactly one [`EPSILON`](Symbol::EPSILON) at every place where a word of `matches`
    /// starts and nowhere else.
    fn match_starts(&self, matches: &Automaton<K>) -> Automaton<K> {
        let mut searcher = matches.reverted();

        // The next match can start anywhere. What is read from an initial state on is always a whole match.
        for &state in &searcher.initial {
            for &key in self.alphabet {
                searcher.delta.insert(state, key, state);
            }
        }

        let mut starts = determinized(&searcher, Some(self.alphabet));
        let mut finals = SparseSet::new();

        for state in starts.states() {
            if !starts.finals.contains(state) {
                finals.insert(state);
                continue;
            }

            let after_match = starts.add_state();
            let post = mem::take(starts.delta.post_mut(state));
            *starts.delta.post_mut(after_match) = post;
            starts.delta.insert(state, Symbol::EPSILON, after_match);

            finals.insert(after_match);
        }

        starts.finals = finals;

        starts.reverted()
    }
}

/// What the transducer for a language does with the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Phase {
    /// It copies symbols up to the start of a match.
    Copying,
    /// It has read a part of a match, which leads to this state.
    Matching(State),
    /// It has read a match and writes the replacement.
    Replacing,
    /// It copies everything after the only match that it replaces.
    CopyingRest,
}

/// The search for the states of the transducer for a language.
struct Search<'a, K: ReplaceKey> {
    construction: &'a Construction<'a, K>,
    /// The deterministic automaton for the matches.
    matches: &'a Automaton<K>,
    /// The automaton that finds the starts of matches.
    starts: &'a Automaton<K>,
    draft: Draft<K>,
    /// The numbers of the states by the state of `starts` and by the phase.
    states: FxHashMap<(State, Phase), State>,
    /// The states that were not visited yet.
    stack: Vec<(State, Phase, State)>,
}

impl<'a, K: ReplaceKey> Search<'a, K> {
    fn new(
        construction: &'a Construction<'a, K>,
        matches: &'a Automaton<K>,
        starts: &'a Automaton<K>,
    ) -> Search<'a, K> {
        Search {
            construction,
            matches,
            starts,
            draft: Draft::new(),
            states: FxHashMap::default(),
            stack: Vec::new(),
        }
    }

    fn run(mut self) -> Transducer<K> {
        for &state in &self.starts.initial {
            let initial = self.state_of(state, Phase::Copying);
            self.draft.automaton().initial.insert(initial);
        }

        while let Some((marked, phase, source)) = self.stack.pop() {
            match phase {
                Phase::Matching(state) => self.expand_match(marked, state, source),
                Phase::Replacing => self.write_replacement(marked, source),
                Phase::Copying | Phase::CopyingRest => self.expand_copy(marked, phase, source),
            }
        }

        self.draft.finish()
    }

    /// Finds the transitions of a state that copies the input.
    fn expand_copy(&mut self, marked: State, phase: Phase, source: State) {
        if self.starts.finals.contains(marked) {
            self.draft.automaton().finals.insert(source);
        }

        for entry in &self.starts.delta[marked] {
            if !entry.key().is_epsilon() {
                let targets = self.states_of(entry.targets(), phase);
                self.draft.copy(source, entry.key(), &targets);

                continue;
            }

            let next_phase = match phase {
                Phase::Copying => self.phase_at(self.matches.initial[0]),
                _ => phase,
            };

            self.read(source, entry.key(), entry.targets(), next_phase);
        }
    }

    /// What to do after a part of a match that leads to the state `matched`.
    fn phase_at(&self, matched: State) -> Phase {
        if self.matches.finals.contains(matched) {
            Phase::Replacing
        } else {
            Phase::Matching(matched)
        }
    }

    /// Finds the transitions of a state that has read a part of a match up to the state `matched`.
    fn expand_match(&mut self, marked: State, matched: State, source: State) {
        let post = &self.starts.delta[marked];
        let others = post.epsilon_targets();

        if !others.is_empty() {
            // Other matches that start inside of this one do not count.
            let nothing = K::from(Symbol::EPSILON);
            self.read(source, nothing, others, Phase::Matching(matched));
        }

        for (entry, step) in post.common(&self.matches.delta[matched]) {
            let shared = entry.key().shared_with(step.key());

            for &matched in step.targets() {
                self.read(source, shared, entry.targets(), self.phase_at(matched));
            }
        }
    }

    /// Adds the transition of a state that has read a match.
    fn write_replacement(&mut self, marked: State, source: State) {
        let next = match self.construction.mode {
            ReplaceMode::All => self.state_of(marked, Phase::Copying),
            ReplaceMode::Single => self.state_of(marked, Phase::CopyingRest),
        };

        let nothing = K::from(Symbol::EPSILON);
        let replacement = self.construction.replacement;
        self.draft.translate(source, nothing, replacement, next);
    }

    /// Adds rounds from `source` that read a symbol of `key`, write nothing, and lead to the states for all `marked`.
    fn read(&mut self, source: State, key: K, marked: &[State], phase: Phase) {
        let targets = self.states_of(marked, phase);
        let writer = self.draft.shared_writer(Symbol::EPSILON.into(), &targets);

        self.draft.insert(source, key, writer);
    }

    /// The sorted states for all `marked` in one phase.
    fn states_of(&mut self, marked: &[State], phase: Phase) -> Vec<State> {
        let states = marked.iter().map(|&marked| self.state_of(marked, phase));
        let mut states = states.collect::<Vec<_>>();
        states.sort_unstable();

        states
    }

    fn state_of(&mut self, marked: State, phase: Phase) -> State {
        *self.states.entry((marked, phase)).or_insert_with(|| {
            let state = self.draft.add_state();
            self.stack.push((marked, phase, state));

            state
        })
    }
}

/// Makes transducers with two tapes that relate each word over an alphabet to the word with matches replaced.
///
/// Words with other symbols are not related to any word.
#[derive(Clone, Debug)]
pub struct Replacer {
    /// Sorted, each symbol once.
    alphabet: Vec<Symbol>,
    mode: ReplaceMode,
}

impl Replacer {
    /// Replaces in words over `alphabet`.
    pub fn new(alphabet: impl IntoIterator<Item: Into<Symbol>>, mode: ReplaceMode) -> Replacer {
        let mut alphabet = alphabet.into_iter().map(Into::into).collect::<Vec<_>>();
        alphabet.sort_unstable();
        alphabet.dedup();

        Replacer { alphabet, mode }
    }

    /// The transducer that replaces the matches of `pattern` by the word `replacement`.
    ///
    /// The result has no jumps and no useless states. For a word as the pattern, its size can grow with the square of
    /// the length of the word. For a language, its size depends neither on the automaton that stands for the language nor
    /// on words of it that start with a shorter one.
    ///
    /// ```
    /// use mata_strings::replace::{NotInAlphabet, ReplaceMode, Replacer};
    ///
    /// let replacer = Replacer::new(b"ab", ReplaceMode::All);
    /// let nft = replacer.replace('a', b"c")?;
    /// assert_eq!(nft.num_states(), 3);
    ///
    /// // Without a replacement, the matches are removed.
    /// let error = replacer.replace('c', b"").unwrap_err();
    /// assert_eq!(error, NotInAlphabet { symbol: 'c'.into() });
    /// # Ok::<(), NotInAlphabet>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotInAlphabet`] if the pattern is a symbol outside of the alphabet. Other patterns with such symbols are not
    /// found.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](mata_core::State::MAX_STATES) states.
    pub fn replace<'a>(
        &self,
        pattern: impl Into<Pattern<'a>>,
        replacement: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<Nft, NotInAlphabet> {
        let replacement = replacement.into_iter().map(Into::into).collect::<Word>();
        Construction::new(&self.alphabet, self.mode, &replacement).replace(pattern.into())
    }
}

/// Error of an alphabet with [`DONT_CARE`](Symbol::DONT_CARE) or [`EPSILON`](Symbol::EPSILON).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("A replace alphabet holds non-empty intervals without DONT_CARE and EPSILON")]
pub struct ReservedSymbol;

/// Makes transducers over intervals that replace matches in words.
///
/// They relate the same words as those of a [`Replacer`] for the symbols of the intervals. A wide interval does not
/// make them larger.
///
/// ```
/// use mata_strings::replace::{IntervalReplacer, ReplaceMode};
/// use mata_core::Interval;
///
/// let all = Interval::new('\0', char::MAX)?;
/// let replacer = IntervalReplacer::new([all], ReplaceMode::All)?;
///
/// // One transition copies all other symbols on each side of a.
/// let nft = replacer.replace('a', b"b")?;
/// assert_eq!(nft.num_states(), 2);
/// assert_eq!(nft.automaton().delta.num_transitions(), 4);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct IntervalReplacer {
    alphabet: IntervalSet,
    mode: ReplaceMode,
}

impl IntervalReplacer {
    /// Replaces in words over the symbols of the intervals in `alphabet`.
    ///
    /// # Errors
    ///
    /// [`ReservedSymbol`] if an interval has a symbol that stands for something else.
    pub fn new(
        alphabet: impl IntoIterator<Item: Into<Interval>>,
        mode: ReplaceMode,
    ) -> Result<IntervalReplacer, ReservedSymbol> {
        let alphabet = alphabet.into_iter().collect::<IntervalSet>();
        let is_reserved = |last: &Interval| last.end() >= Symbol::DONT_CARE;

        if alphabet.last().is_some_and(is_reserved) {
            return Err(ReservedSymbol);
        }

        Ok(IntervalReplacer { alphabet, mode })
    }

    /// The transducer that replaces the matches of `pattern` by the word `replacement`.
    ///
    /// For a word as the pattern, the size of the result can grow with the square of the length of the word.
    ///
    /// # Errors
    ///
    /// [`NotInAlphabet`] if the pattern is a symbol outside of the alphabet. Other patterns with such symbols are not
    /// found.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](mata_core::State::MAX_STATES) states.
    pub fn replace<'a>(
        &self,
        pattern: impl Into<Pattern<'a, Interval>>,
        replacement: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<IntervalNft, NotInAlphabet> {
        let replacement = replacement.into_iter().map(Into::into).collect::<Word>();
        Construction::new(&self.alphabet, self.mode, &replacement).replace(pattern.into())
    }
}

/// The deterministic automaton for the words of `nfa` over some of the `symbols`, or over any without them.
/// [`EPSILON`](Symbol::EPSILON) is a symbol like the others.
fn determinized<K: Key>(nfa: &Automaton<K>, symbols: Option<&[K]>) -> Automaton<K> {
    nfa.determinize_with(Determinization {
        symbols,
        epsilon: Epsilon::Symbol,
        ..Determinization::default()
    })
}

/// The length of the longest prefix of `word` that ends the input, for each number of symbols of the word that were
/// read before and for each of its sorted `symbols` that comes next.
fn kept_after(word: &[Symbol], symbols: &[Symbol]) -> Vec<usize> {
    let num_symbols = symbols.len();
    let borders = borders(word);
    let mut kept = vec![0; word.len() * num_symbols];

    for (state, symbol) in word.iter().enumerate() {
        let row = state * num_symbols;

        if state > 0 {
            let shorter = borders[state - 1] * num_symbols;
            kept.copy_within(shorter..shorter + num_symbols, row);
        }

        let column = symbols
            .binary_search(symbol)
            .expect("the symbols are those of the word");

        kept[row + column] = state + 1;
    }

    kept
}

/// For each nonempty prefix of `word`, the length of its longest proper suffix that is a prefix of `word` too.
fn borders(word: &[Symbol]) -> Vec<usize> {
    let mut borders = vec![0; word.len()];

    for index in 1..word.len() {
        let mut len = borders[index - 1];

        while len > 0 && word[index] != word[len] {
            len = borders[len - 1];
        }

        borders[index] = len + usize::from(word[index] == word[len]);
    }

    borders
}

/// What a path from level 0 to level 0 reads, which takes nothing from the first tape and `word` from the second one.
fn translation<K: Key>(word: &[Symbol]) -> impl ExactSizeIterator<Item = K> {
    (0..2 * word.len()).map(|index| {
        if index % 2 == 0 {
            Symbol::EPSILON.into()
        } else {
            word[index / 2].into()
        }
    })
}
