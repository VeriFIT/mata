//! Accepted words.
//!
//! First come the searches for one word, then the iterators over [all words](Nfa::words) and over those of the
//! [least](Nfa::shortest_words) or the greatest length, which share a depth-first search over the prefixes of words,
//! and then the [lengths](Automaton::word_lengths) of all words.

use std::borrow::Cow;
use std::collections::{BTreeSet, VecDeque};
use std::iter::FusedIterator;
use std::mem;

use mata_types::ids::Distance;

use super::search::{Step, word_to};
use super::{Distances, Epsilon, Frontier};
use crate::delta::{Entry, StateUnion};
use crate::{Automaton, IntervalNfa, IntervalSet, Key, KeyGroups, Nfa, State, Symbol, Word};

impl<K: Key> Automaton<K> {
    /// Some accepted word, or `None` if there is none. It has the first symbol of every interval on the way, and it can
    /// be long. [`find_shortest_word`](Automaton::find_shortest_word) gives a shortest one.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa::from_word(b"ab") | &Nfa::from_word(b"c");
    /// let word = nfa.find_accepted_word().expect("there are two");
    /// assert!(nfa.accepts(&word));
    /// ```
    #[must_use]
    pub fn find_accepted_word(&self) -> Option<Word> {
        self.find_accepted_word_with(Epsilon::default())
    }

    /// Does the same as [`find_accepted_word`](Automaton::find_accepted_word), where `epsilon` says which transitions
    /// read nothing.
    #[must_use]
    pub fn find_accepted_word_with(&self, epsilon: Epsilon) -> Option<Word> {
        if self.finals.is_empty() {
            return None;
        }

        if self.has_accepting_start() {
            return Some(Word::new());
        }

        let mut is_visited = vec![false; self.num_states()];
        // The word that leads to the current state, and the moves left to follow from every state on the way there.
        let mut word = Word::new();
        let mut path = Vec::new();

        for &initial in &self.initial {
            if mem::replace(&mut is_visited[initial], true) {
                continue;
            }

            path.push(self.delta[initial].moves());

            while let Some(moves) = path.last_mut() {
                let Some((key, next)) = moves.find(|&(_, target)| !is_visited[target]) else {
                    path.pop();
                    word.pop();

                    continue;
                };

                word.push(key.first_symbol());

                if self.finals.contains(next) {
                    epsilon.remove_from(&mut word);
                    return Some(word);
                }

                is_visited[next] = true;
                path.push(self.delta[next].moves());
            }
        }

        None
    }

    /// A shortest accepted word, or `None` if there is none.
    ///
    /// Symbols that read nothing are neither in the word nor in its length. Of an interval, it has the first symbol.
    ///
    /// ```
    /// use mata_core::nfa::Epsilon;
    /// use mata_core::{Interval, IntervalNfa, Symbol};
    ///
    /// let mut nfa = IntervalNfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(1);
    /// nfa.delta.insert(0, Interval::new(5_u32, 8_u32)?, 1);
    ///
    /// assert_eq!(nfa.find_shortest_word(), Some(vec![Symbol::new(5)]));
    /// assert_eq!(nfa.find_shortest_word_with(Epsilon::NothingFrom(Symbol::new(8))), Some(vec![]));
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn find_shortest_word(&self) -> Option<Word> {
        self.find_shortest_word_with(Epsilon::default())
    }

    /// Does the same as [`find_shortest_word`](Automaton::find_shortest_word), where `epsilon` says which transitions
    /// read nothing.
    #[must_use]
    pub fn find_shortest_word_with(&self, epsilon: Epsilon) -> Option<Word> {
        if self.finals.is_empty() {
            return None;
        }

        if self.has_accepting_start() {
            return Some(Word::new());
        }

        // The number of symbols that the best path to each state reads, and the last step of this path.
        let mut lengths = vec![Distance::NO_PATH; self.num_states()];
        let mut steps = vec![Step::root(State::default()); self.num_states()];
        let mut queue = VecDeque::with_capacity(self.initial.len());

        for &state in &self.initial {
            lengths[state] = Distance::ZERO;
            steps[state] = Step::root(state);
            queue.push_back(state);
        }

        // The queue holds states at two lengths at most, the shorter one in front.
        while let Some(state) = queue.pop_front() {
            if self.finals.contains(state) {
                let mut word = word_to(state, |state| steps[state]);
                epsilon.remove_from(&mut word);

                return Some(word);
            }

            for entry in &self.delta[state] {
                let key = entry.key();
                let reads_nothing = epsilon
                    .first()
                    .is_some_and(|first| first <= key.last_symbol());

                let (length, symbol) = if reads_nothing {
                    (lengths[state], key.last_symbol())
                } else {
                    (lengths[state].next(), key.first_symbol())
                };

                for &target in entry.targets() {
                    if lengths[target] <= length {
                        continue;
                    }

                    lengths[target] = length;
                    steps[target] = Step {
                        parent: state,
                        symbol,
                    };

                    if reads_nothing {
                        queue.push_front(target);
                    } else {
                        queue.push_back(target);
                    }
                }
            }
        }

        None
    }

    /// Whether the empty word is accepted and no other one.
    #[must_use]
    pub fn accepts_only_empty_word(&self) -> bool {
        self.accepts_only_empty_word_with(Epsilon::default())
    }

    /// Does the same as [`accepts_only_empty_word`](Automaton::accepts_only_empty_word), where `epsilon` says which
    /// transitions read nothing.
    #[must_use]
    pub fn accepts_only_empty_word_with(&self, epsilon: Epsilon) -> bool {
        let automaton = self.without_epsilon(epsilon);
        let is_useful = automaton.useful_marks(&automaton.initial, &automaton.finals);

        let mut goes_on = automaton
            .initial
            .iter()
            .filter(|&&state| is_useful[state])
            .map(|&state| {
                let mut successors = automaton.delta[state].successors();
                successors.any(|target| is_useful[target])
            })
            .peekable();

        goes_on.peek().is_some() && goes_on.all(|goes_on| !goes_on)
    }
}

/// The order in which the accepted words are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WordOrder {
    /// The shorter ones first, and those of one length in the order of their symbols. Every length takes its own
    /// search, which goes through the prefixes of the words again. This is the default.
    #[default]
    ShortestFirst,
    /// That of a dictionary, so every word comes right after its prefixes. One search finds all words.
    Dictionary,
}

/// Which accepted words are listed and how, see [`words_with`](Nfa::words_with).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WordsOptions {
    /// The most symbols that a word can have. By default, there is no limit.
    pub max_len: usize,
    /// The order of the words.
    pub order: WordOrder,
    /// Which transitions read nothing. The words do not have their symbols.
    pub epsilon: Epsilon,
}

impl Default for WordsOptions {
    fn default() -> WordsOptions {
        WordsOptions {
            max_len: usize::MAX,
            order: WordOrder::default(),
            epsilon: Epsilon::default(),
        }
    }
}

/// Goes through the prefixes of words in the order of a dictionary and finds the states after each.
///
/// Whoever runs the search removes the states of a prefix that are of no use, and [opens](PrefixSearch::open) the
/// prefix if longer ones are of interest.
#[derive(Clone, Debug)]
struct PrefixSearch<'a> {
    nfa: &'a Nfa,
    /// The first symbol that reads nothing.
    first_epsilon: Option<Symbol>,
    word: Word,
    /// The states after `word`.
    states: Vec<State>,
    /// Whether the search is before the empty word.
    is_at_start: bool,
    union: StateUnion,
    /// Memory for the steps that read nothing.
    frontier: Frontier,
    /// The transitions that are left for every open prefix of `word`. Those past `num_open` are kept for their memory.
    branches: Vec<KeyGroups<'a>>,
    num_open: usize,
}

impl<'a> PrefixSearch<'a> {
    /// A search that has to be started first.
    fn new(nfa: &'a Nfa, epsilon: Epsilon) -> PrefixSearch<'a> {
        PrefixSearch {
            nfa,
            first_epsilon: epsilon.first(),
            word: Word::new(),
            states: Vec::new(),
            is_at_start: false,
            union: StateUnion::new(),
            frontier: Frontier::new(),
            branches: Vec::new(),
            num_open: 0,
        }
    }

    /// Starts again before the empty word, which leads to `states`.
    fn start(&mut self, states: &[State]) {
        self.is_at_start = true;
        self.word.clear();
        self.states.clear();
        self.states.extend_from_slice(states);
        self.close_states();
        self.num_open = 0;
    }

    /// Goes to the next prefix and says whether there is any. It is the empty word or has one symbol more than an open
    /// prefix.
    fn next_prefix(&mut self) -> bool {
        if mem::take(&mut self.is_at_start) {
            return true;
        }

        while let Some(last) = self.num_open.checked_sub(1) {
            self.word.truncate(last);

            // No letter comes after a symbol that reads nothing.
            if let Some((symbol, entries)) = self.branches[last].next_group()
                && self.first_epsilon.is_none_or(|first| symbol < first)
            {
                let targets = self
                    .union
                    .unite(entries.iter().map(|entry| entry.targets()));

                self.word.push(symbol);
                self.states.clear();
                self.states.extend_from_slice(targets);
                self.close_states();

                return true;
            }

            self.num_open = last;
        }

        false
    }

    /// Adds the states that `states` reach without reading anything.
    fn close_states(&mut self) {
        if let Some(first) = self.first_epsilon {
            self.frontier.start(&self.states);
            self.frontier.close_from(self.nfa, first);
            self.states.clear();
            self.states.extend_from_slice(&self.frontier);
        }
    }

    /// The entries of the transitions from `state` that read a symbol.
    fn letters_from(&self, state: State) -> impl Iterator<Item = &'a Entry> {
        let first_epsilon = self.first_epsilon;
        let entries = self.nfa.delta[state].iter();

        entries.take_while(move |entry| first_epsilon.is_none_or(|first| entry.key() < first))
    }

    /// Adds the prefixes that continue `word` from `states` to the search.
    fn open(&mut self) {
        if self.num_open == self.branches.len() {
            self.branches.push(KeyGroups::new());
        }

        let delta = &self.nfa.delta;
        self.branches[self.num_open].start(self.states.iter().map(|&state| &delta[state]));
        self.num_open += 1;
    }
}

/// The words that an automaton accepts.
///
/// [`words`](Nfa::words) and [`words_with`](Nfa::words_with) return it.
//
// A depth-first search over the sets of states that the prefixes lead to. States from which no final state is within
// reach are left out, so every branch ends with a word.
#[derive(Clone, Debug)]
pub struct Words<'a> {
    nfa: &'a Nfa,
    /// The length of the shortest word that is accepted from each state.
    distances: Distances,
    options: WordsOptions,
    /// The greatest length of the words in this search.
    limit: usize,
    /// Whether there are words above the limit.
    is_cut_off: bool,
    search: PrefixSearch<'a>,
}

impl<'a> Words<'a> {
    fn new(nfa: &'a Nfa, options: WordsOptions) -> Words<'a> {
        let mut search = PrefixSearch::new(nfa, options.epsilon);
        search.start(&nfa.initial);

        Words {
            nfa,
            distances: nfa.without_epsilon(options.epsilon).distances_to_final(),
            options,
            limit: match options.order {
                WordOrder::ShortestFirst => 0,
                WordOrder::Dictionary => options.max_len,
            },
            is_cut_off: false,
            search,
        }
    }

    /// Does the same as [`next`](Iterator::next), but borrows the word, which saves a copy.
    pub fn next_word(&mut self) -> Option<&[Symbol]> {
        loop {
            while self.search.next_prefix() {
                if self.enter() {
                    return Some(&self.search.word);
                }
            }

            if !self.is_cut_off || self.limit == self.options.max_len {
                return None;
            }

            self.limit += 1;
            self.is_cut_off = false;
            self.search.start(&self.nfa.initial);
        }
    }

    /// Opens the prefix that the search is at and says whether it is a word to return.
    fn enter(&mut self) -> bool {
        let most_left = self.limit - self.search.word.len();

        self.search.states.retain(|&state| {
            let distance = self.distances.get(state);
            self.is_cut_off |= distance.is_some_and(|distance| distance > most_left);

            distance.is_some_and(|distance| distance <= most_left)
        });

        if most_left == 0 {
            self.is_cut_off = self.is_cut_off || self.is_extendable();
        } else if !self.search.states.is_empty() {
            self.search.open();
        }

        (self.options.order == WordOrder::Dictionary || most_left == 0)
            && self.nfa.is_accepting(&self.search.states)
    }

    /// Whether a longer word starts with the prefix.
    fn is_extendable(&self) -> bool {
        self.search
            .states
            .iter()
            .flat_map(|&state| self.search.letters_from(state))
            .flat_map(Entry::targets)
            .any(|&target| self.distances.get(target).is_some())
    }
}

impl Iterator for Words<'_> {
    type Item = Word;

    fn next(&mut self) -> Option<Word> {
        self.next_word().map(<[Symbol]>::to_vec)
    }
}

impl FusedIterator for Words<'_> {}

impl Nfa {
    /// The accepted words, the shorter ones first and those of one length in the order of their symbols.
    ///
    /// Each word comes once, whatever the number of its runs. The iterator ends if the language is finite.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let [a, b] = ['a', 'b'].map(Symbol::from);
    /// let words = Nfa::universal([a, b]).words().take(5).collect::<Vec<_>>();
    /// assert_eq!(words, [vec![], vec![a], vec![b], vec![a, a], vec![a, b]]);
    /// ```
    #[must_use]
    pub fn words(&self) -> Words<'_> {
        self.words_with(WordsOptions::default())
    }

    /// The accepted words of at most `max_len` symbols in the order of [`words`](Nfa::words).
    #[must_use]
    pub fn words_up_to(&self, max_len: usize) -> Words<'_> {
        self.words_with(WordsOptions {
            max_len,
            ..WordsOptions::default()
        })
    }

    /// The accepted words of at most `max_len` symbols in the order of a dictionary, so every word comes right after
    /// its prefixes.
    ///
    /// The search for a word goes down to `max_len` where no shorter word is accepted, and takes memory for every
    /// symbol on the way. Without a bound on the length, `0*1` has no first word.
    #[must_use]
    pub fn sorted_words_up_to(&self, max_len: usize) -> Words<'_> {
        self.words_with(WordsOptions {
            max_len,
            order: WordOrder::Dictionary,
            ..WordsOptions::default()
        })
    }

    /// The accepted words that `options` ask for, each of them once.
    #[must_use]
    pub fn words_with(&self, options: WordsOptions) -> Words<'_> {
        Words::new(self, options)
    }

    /// The symbols that are accepted as words of length one.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(1);
    /// nfa.delta.insert(0, 'a', 1);
    /// nfa.delta.insert(0, 'b', 0);
    ///
    /// assert_eq!(nfa.accepted_symbols(), [Symbol::from('a')].into());
    /// ```
    #[must_use]
    pub fn accepted_symbols(&self) -> BTreeSet<Symbol> {
        self.accepted_symbols_with(Epsilon::default())
    }

    /// Does the same as [`accepted_symbols`](Nfa::accepted_symbols), where `epsilon` says which transitions read
    /// nothing.
    #[must_use]
    pub fn accepted_symbols_with(&self, epsilon: Epsilon) -> BTreeSet<Symbol> {
        let automaton = self.without_epsilon(epsilon);
        let mut symbols = BTreeSet::new();
        let mut groups = KeyGroups::new();
        let posts = automaton
            .initial
            .iter()
            .map(|&state| &automaton.delta[state]);

        groups.start(posts);

        while let Some((symbol, entries)) = groups.next_group() {
            let is_accepted = entries
                .iter()
                .any(|entry| automaton.is_accepting(entry.targets()));

            if is_accepted {
                symbols.insert(symbol);
            }
        }

        symbols
    }
}

impl IntervalNfa {
    /// The symbols that are accepted as words of length one.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa};
    ///
    /// let letters = Interval::new('a', 'z')?;
    /// let mut nfa = IntervalNfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(1);
    /// nfa.delta.insert(0, letters, 1);
    ///
    /// assert_eq!(*nfa.accepted_symbols(), [letters]);
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    #[must_use]
    pub fn accepted_symbols(&self) -> IntervalSet {
        self.accepted_symbols_with(Epsilon::default())
    }

    /// Does the same as [`accepted_symbols`](IntervalNfa::accepted_symbols), where `epsilon` says which transitions
    /// read nothing.
    #[must_use]
    pub fn accepted_symbols_with(&self, epsilon: Epsilon) -> IntervalSet {
        let automaton = self.without_epsilon(epsilon);

        automaton
            .initial
            .iter()
            .flat_map(|&state| &automaton.delta[state])
            .filter(|entry| automaton.is_accepting(entry.targets()))
            .map(Entry::key)
            .collect()
    }
}

/// The shortest or the longest words of an automaton, all of one length.
///
/// [`shortest_words`](Nfa::shortest_words) and [`longest_words`](Nfa::longest_words) return it. Each word comes once,
/// whatever the number of its runs.
//
// The search keeps only states from which a run of just the right length leads to a final state, so every branch ends
// with a word.
#[derive(Clone, Debug)]
pub struct EqualLengthWords<'a> {
    /// The length of the runs from every state that belong to these words. States past the end have none.
    run_lengths: Cow<'a, [Distance]>,
    /// The length of the words.
    length: usize,
    search: PrefixSearch<'a>,
}

impl EqualLengthWords<'_> {
    /// Does the same as [`next`](Iterator::next), but borrows the word, which saves a copy.
    pub fn next_word(&mut self) -> Option<&[Symbol]> {
        while self.search.next_prefix() {
            if self.enter() {
                return Some(&self.search.word);
            }
        }

        None
    }

    /// Opens the prefix that the search is at and says whether it is a word to return.
    fn enter(&mut self) -> bool {
        let left = self.length - self.search.word.len();

        self.search.states.retain(|state| {
            self.run_lengths
                .get(state.index())
                .is_some_and(|length| length.get() == Some(left))
        });

        let has_runs = !self.search.states.is_empty();

        if has_runs && left > 0 {
            self.search.open();
        }

        has_runs && left == 0
    }
}

impl Iterator for EqualLengthWords<'_> {
    type Item = Word;

    fn next(&mut self) -> Option<Word> {
        self.next_word().map(<[Symbol]>::to_vec)
    }
}

impl FusedIterator for EqualLengthWords<'_> {}

impl Nfa {
    /// The shortest accepted words in the order of their symbols.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let [a, b] = ['a', 'b'].map(Symbol::from);
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(1);
    /// nfa.delta.insert(0, a, 0);
    /// nfa.delta.insert(0, a, 1);
    /// nfa.delta.insert(0, b, 1);
    ///
    /// assert_eq!(nfa.shortest_words().collect::<Vec<_>>(), [[a], [b]]);
    /// ```
    #[must_use]
    pub fn shortest_words(&self) -> EqualLengthWords<'_> {
        self.shortest_words_with(Epsilon::default())
    }

    /// Does the same as [`shortest_words`](Nfa::shortest_words), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn shortest_words_with(&self, epsilon: Epsilon) -> EqualLengthWords<'_> {
        let distances = Vec::from(self.without_epsilon(epsilon).distances_to_final());
        self.shortest_words_within(&self.initial, distances.into(), epsilon)
    }

    /// The shortest words that lead from any of `states` to a final state.
    ///
    /// `distances` has the length of the shortest path from every state to a final one, as
    /// [`distances_to_final`](Nfa::distances_to_final) finds them. States past its end have no words.
    /// [`EPSILON`](Symbol::EPSILON) is a symbol like the others.
    #[doc(hidden)]
    #[must_use]
    pub fn shortest_words_from<'a>(
        &'a self,
        states: &[State],
        distances: &'a [Distance],
    ) -> EqualLengthWords<'a> {
        self.shortest_words_within(states, distances.into(), Epsilon::Symbol)
    }

    fn shortest_words_within<'a>(
        &'a self,
        states: &[State],
        distances: Cow<'a, [Distance]>,
        epsilon: Epsilon,
    ) -> EqualLengthWords<'a> {
        let length = states
            .iter()
            .filter_map(|state| distances.get(state.index()))
            .min()
            .and_then(|distance| distance.get())
            .unwrap_or(0);

        let mut search = PrefixSearch::new(self, epsilon);
        search.start(states);

        EqualLengthWords {
            run_lengths: distances,
            length,
            search,
        }
    }

    /// The longest accepted words in the order of their symbols, or `None` if there are infinitely many words.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.extend([0, 1]);
    /// nfa.delta.insert(0, 'a', 1);
    /// assert_eq!(nfa.longest_words().unwrap().collect::<Vec<_>>(), [[Symbol::from('a')]]);
    ///
    /// nfa.delta.insert(1, 'a', 0);
    /// assert!(nfa.longest_words().is_none());
    /// ```
    #[must_use]
    pub fn longest_words(&self) -> Option<EqualLengthWords<'_>> {
        self.longest_words_with(Epsilon::default())
    }

    /// Does the same as [`longest_words`](Nfa::longest_words), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn longest_words_with(&self, epsilon: Epsilon) -> Option<EqualLengthWords<'_>> {
        let mut automaton = self.without_epsilon(epsilon);

        // The search below also comes to the states that only transitions without a symbol lead to.
        if let Cow::Owned(automaton) = &mut automaton {
            automaton.initial = self.reachable_states().iter().collect();
        }

        let lengths = automaton.longest_paths_to_final()?;

        let length = self
            .initial
            .iter()
            .filter_map(|state| lengths[*state].get())
            .max()
            .unwrap_or(0);

        let mut search = PrefixSearch::new(self, epsilon);
        search.start(&self.initial);

        Some(EqualLengthWords {
            run_lengths: lengths.into(),
            length,
            search,
        })
    }

    /// The length of the longest path from every reachable state to a final one.
    ///
    /// There is no result if a path can have any length.
    fn longest_paths_to_final(&self) -> Option<Vec<Distance>> {
        let mut lengths = vec![Distance::NO_PATH; self.num_states()];
        let mut sccs = self.sccs();

        // The components that a component leads to come before it.
        while let Some(component) = sccs.next_component() {
            let longest = component
                .iter()
                .filter_map(|&state| self.longest_path_over(state, &lengths))
                .max();

            let Some(longest) = longest else {
                continue;
            };

            if component.len() > 1 || self.has_self_loop(component[0]) {
                return None;
            }

            lengths[component[0]] = Distance::new(longest);
        }

        Some(lengths)
    }

    /// The length of the longest path from `state` to a final state whose next state has one of the `lengths`.
    fn longest_path_over(&self, state: State, lengths: &[Distance]) -> Option<usize> {
        self.delta[state]
            .successors()
            .filter_map(|target| lengths[target].get())
            .max()
            .map(|length| length + 1)
            .or_else(|| self.finals.contains(state).then_some(0))
    }
}

/// The numbers `least`, `least + period`, `least + 2 * period` and so on, or just `least` if `period` is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lengths {
    /// The first number.
    pub least: usize,
    /// The difference between one number and the next.
    pub period: usize,
}

impl<K: Key> Automaton<K> {
    /// The lengths of all accepted words, sorted.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::nfa::Lengths;
    ///
    /// // Accepts a word if its length is 1, 3, 5 and so on.
    /// let mut nfa = Nfa::new();
    /// nfa.initial.insert(0);
    /// nfa.finals.insert(1);
    /// nfa.delta.insert(0, 'a', 1);
    /// nfa.delta.insert(1, 'b', 0);
    ///
    /// assert_eq!(nfa.word_lengths(), [Lengths { least: 1, period: 2 }]);
    /// ```
    #[must_use]
    pub fn word_lengths(&self) -> Vec<Lengths> {
        self.word_lengths_with(Epsilon::default())
    }

    /// Does the same as [`word_lengths`](Automaton::word_lengths), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn word_lengths_with(&self, epsilon: Epsilon) -> Vec<Lengths> {
        // With one symbol, a deterministic automaton is a path whose last state may lead back to one of the others.
        let path = self
            .without_epsilon(epsilon)
            .one_letter_automaton(Symbol::default())
            .determinize();

        let distances = path.distances_from_initial();

        let cycle = path.delta.transitions().find_map(|transition| {
            let last = distances.get(transition.source)?;
            let first = distances.get(transition.target)?;

            (first <= last).then(|| (first, last - first + 1))
        });

        let mut lengths = path
            .finals
            .iter()
            .filter_map(|&state| distances.get(state))
            .map(|least| {
                let period = cycle
                    .filter(|&(first, _)| first <= least)
                    .map_or(0, |(_, length)| length);

                Lengths { least, period }
            })
            .collect::<Vec<_>>();

        lengths.sort_unstable();

        lengths
    }
}
