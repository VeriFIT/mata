//! Chains of transducers with two tapes, where each one reads what the one before it writes.
//!
//! What a chain minimizes on the way comes first, then the [`Chain`] itself, the [`Search`] for words that it relates,
//! and the composition of two transducers, which is a simpler one than that of [`compose`](Nft::compose).

use std::borrow::Cow;
use std::ops::{ControlFlow, Range};
use std::{iter, mem, slice};

use indexmap::IndexSet;
use mata_types::LimitReached;
use rustc_hash::{FxBuildHasher, FxHashMap};
use thiserror::Error;

use super::insert::to_keys;
use super::{JumpMode, LevelError, Levels, Nft};
use crate::delta::{Common, Entry, Post};
use crate::nfa::{Determinization, Predecessors};
use crate::{Delta, Level, Nfa, Renaming, SparseSet, State, Symbol};

/// The most states of a transducer that is minimized automatically, and of a composition while no minimization has
/// helped yet.
const MAX_STATES_AT_FIRST: usize = 10_000;
/// The most states of a composition that is minimized after a minimization has helped.
const MAX_STATES_AFTER_SUCCESS: usize = 100_000;
/// How much larger than one that was minimized in vain a composition has to be for another try, and how much larger
/// than the transducer its deterministic automaton can get. After the first one of the chain that gets larger than
/// this, the deterministic automaton of another one cannot get larger than the transducer.
const GROWTH: usize = 4;

/// Why transducers do not form a chain, or why a chain cannot be applied to a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ChainError {
    /// There is no transducer.
    #[error("expected at least one operand")]
    Empty,
    /// A transducer does not have two tapes.
    #[error("expected two tapes")]
    NumTapes,
    /// The levels of a transducer break a rule.
    #[error(transparent)]
    Level(#[from] LevelError),
    /// A transducer has a transition under [`DONT_CARE`](Symbol::DONT_CARE).
    #[error("DONT_CARE is not supported")]
    DontCare,
    /// The word has a [`DONT_CARE`](Symbol::DONT_CARE).
    #[error("DONT_CARE is not supported in the input word")]
    DontCareInWord,
}

/// Which transducers of a chain and which compositions of its first ones are minimized before they are composed.
///
/// This does not change the words that the chain relates. A minimal transducer keeps a composition from multiplying
/// equivalent ways, which can make a long chain orders of magnitude faster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChainMinimization {
    /// None.
    Never,
    /// Those that are small, if this makes them smaller and takes few steps. This is the default.
    ///
    /// Two of them of which at least one is deterministic are first composed as they are. They are minimized only if
    /// the composition gets more transitions than both of them have.
    #[default]
    Automatic,
    /// All of them. This can take exponential time.
    Always,
}

/// Decides what to minimize while a chain is composed.
///
/// It takes and gives only the automata of the transducers. The level of a state is not lost, as it is the parity of
/// the length of the ways to the state.
struct Shrinking {
    minimization: ChainMinimization,
    /// Whether a minimization has removed states.
    has_succeeded: bool,
    /// The number of states of the last composition that was minimized in vain.
    failed_size: usize,
    /// How much larger than the transducer the deterministic automaton of one of the chain can get.
    link_growth: usize,
}

impl Shrinking {
    fn new(minimization: ChainMinimization) -> Shrinking {
        Shrinking {
            minimization,
            has_succeeded: false,
            failed_size: 0,
            link_growth: GROWTH,
        }
    }

    /// The minimal transducer for one of the chain, if it is worth it.
    fn shrink_link(&mut self, link: &Nfa) -> Option<Nfa> {
        let minimal = self.shrink(
            link,
            link.num_states() <= MAX_STATES_AT_FIRST,
            self.link_growth,
        );

        if minimal.is_err() {
            self.link_growth = 1;
        }

        minimal.ok().flatten()
    }

    /// The minimal transducer for a composition of the first transducers, if it is worth it.
    fn shrink_composition(&mut self, composition: &Nfa) -> Option<Nfa> {
        let num_states = composition.num_states();

        let max_states = if self.has_succeeded {
            MAX_STATES_AFTER_SUCCESS
        } else {
            MAX_STATES_AT_FIRST
        };

        let is_worth_it = num_states <= max_states && num_states >= GROWTH * self.failed_size;
        let minimal = self.shrink(composition, is_worth_it, GROWTH).ok().flatten();

        if is_worth_it && minimal.is_none() {
            self.failed_size = num_states;
        }

        minimal
    }

    fn shrink(
        &mut self,
        nfa: &Nfa,
        is_worth_it: bool,
        growth: usize,
    ) -> Result<Option<Nfa>, LimitReached> {
        match self.minimization {
            ChainMinimization::Never => Ok(None),
            ChainMinimization::Always => minimize(nfa, usize::MAX).map(Some),
            ChainMinimization::Automatic if !is_worth_it => Ok(None),
            ChainMinimization::Automatic => {
                let num_states = nfa.num_states();
                let minimal = minimize(nfa, growth * num_states)?;
                self.has_succeeded |= minimal.num_states() < num_states;

                // A minimal transducer with more transitions could make the composition larger.
                Ok((4 * minimal.num_states() < 3 * num_states).then_some(minimal))
            }
        }
    }
}

/// The most tuples of states that the search through a whole chain finds.
const MAX_TUPLES: usize = 10_000;
/// The most states in all these tuples, which are most of the memory of the search.
const MAX_STATES_IN_TUPLES: usize = 1 << 24;

/// How much a [`Search`] may do.
#[derive(Clone, Copy, Debug)]
struct Budget {
    /// The most tuples of states that it finds.
    tuples: usize,
    /// The most moves of single transducers. A move of the chain can branch in each of them, so that a few tuples
    /// already have exponentially many.
    moves: usize,
}

impl Budget {
    const UNLIMITED: Budget = Budget {
        tuples: usize::MAX,
        moves: usize::MAX,
    };

    /// For the tuples of a whole chain of so many transducers.
    fn of_chain(num_links: usize) -> Budget {
        Budget {
            tuples: MAX_TUPLES.min(MAX_STATES_IN_TUPLES / num_links),
            moves: 4_000_000,
        }
    }
}

/// Transducers with two tapes, each of which reads what the one before it writes.
///
/// The chain relates a word to all words that the last transducer can write if the first one reads the word. The
/// transducers cannot have transitions under [`DONT_CARE`](Symbol::DONT_CARE).
///
/// ```
/// use mata_core::nft::{Chain, ChainMinimization};
/// use mata_core::{Nfa, Nft};
///
/// // Relates each word over `from` to the word over `to` with the same length.
/// let replacing = |from: u8, to: u8| {
///     let automaton = Nfa {
///         delta: [(0, from, 1), (1, to, 0)].into(),
///         initial: [0].into(),
///         finals: [0].into(),
///     };
///
///     Nft::from_interleaved(automaton, 2)
/// };
///
/// let transducers = [replacing(b'a', b'b')?, replacing(b'b', b'c')?];
/// let chain = Chain::new(&transducers)?;
///
/// let composition = chain.compose(ChainMinimization::Automatic);
/// assert!(composition.is_equivalent_to(&replacing(b'a', b'c')?)?);
///
/// let image = chain.apply(b"aa")?;
/// assert!(image.is_equivalent_to(&Nfa::from_word(b"cc")));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct Chain<'a> {
    /// The transducers, without jumps.
    links: Vec<Cow<'a, Nft>>,
}

impl<'a> Chain<'a> {
    /// The chain of the transducers in the given order.
    ///
    /// # Errors
    ///
    /// A [`ChainError`] if there is no transducer or if one of them does not fit the description of a chain.
    pub fn new(transducers: impl IntoIterator<Item = &'a Nft>) -> Result<Chain<'a>, ChainError> {
        let transducers = transducers.into_iter().collect::<Vec<_>>();

        if transducers.is_empty() {
            return Err(ChainError::Empty);
        }

        for nft in &transducers {
            if nft.levels.num_levels() != 2 {
                return Err(ChainError::NumTapes);
            }

            nft.check_levels()?;
        }

        let links = transducers
            .into_iter()
            .map(|nft| {
                if has_dont_care(&nft.automaton) {
                    Err(ChainError::DontCare)
                } else {
                    Ok(nft.read_as(JumpMode::default()).unwound())
                }
            })
            .collect::<Result<_, _>>()?;

        Ok(Chain { links })
    }

    /// The transducer with the first and the last tape of the chain, where every state is on an accepting run.
    ///
    /// It relates the same words as the chain. Where it has [`EPSILON`](Symbol::EPSILON) on a tape is not specified.
    ///
    /// # Panics
    ///
    /// If the result or a composition of the first transducers has more than [`MAX_STATES`](State::MAX_STATES) states,
    /// counted before the states on no accepting run are removed.
    #[must_use]
    pub fn compose(&self, minimization: ChainMinimization) -> Nft {
        compose_links(&self.links, minimization)
    }

    /// Whether the chain relates no words.
    ///
    /// This searches for a run through all transducers at the same time and stops at the first accepting one. If the
    /// search takes too long, it [composes](Chain::compose) all of them but the last one and searches for a run through
    /// the composition and the last one.
    #[must_use]
    pub fn is_lang_empty(&self) -> bool {
        let links = self.links.iter().map(|link| &link.automaton);
        let links = links.collect::<Vec<_>>();

        let budget = Budget::of_chain(links.len());

        is_empty_within(&links, budget).unwrap_or_else(|_| self.is_last_step_empty())
    }

    /// Whether the composition of the last transducer with the composition of the others relates no words.
    fn is_last_step_empty(&self) -> bool {
        let (last, others) = self.links.split_last().expect("a chain is not empty");
        let right = &last.automaton;

        let left = match others {
            [] => return right.is_lang_empty(),
            [first] => Cow::Borrowed(&first.automaton),
            _ => Cow::Owned(compose_links(others, ChainMinimization::Automatic).automaton),
        };

        let is_composed = others.len() > 1;

        // A search as long as the transducers are usually decides sooner than a minimization.
        if is_composed || left.is_deterministic() || right.is_deterministic() {
            let budget = Budget {
                moves: left.delta.num_transitions() + right.delta.num_transitions(),
                ..Budget::UNLIMITED
            };

            if let Ok(is_empty) = is_empty_within(&[&left, right], budget) {
                return is_empty;
            }
        }

        let mut shrinking = Shrinking::new(ChainMinimization::Automatic);

        let small_left = if is_composed {
            shrinking.shrink_composition(&left)
        } else {
            shrinking.shrink_link(&left)
        };

        let small_right = shrinking.shrink_link(right);

        let links = [
            small_left.as_ref().unwrap_or(&left),
            small_right.as_ref().unwrap_or(right),
        ];

        is_empty(&links)
    }

    /// The automaton for the words to which the chain relates `word`, where every state is on an accepting run.
    ///
    /// For all words of an automaton, compose it with the transducers as in the example of the module
    /// [`nft`](crate::nft).
    ///
    /// [`EPSILON`](Symbol::EPSILON) in the word stands for no letter. The automaton can have transitions under it.
    ///
    /// # Errors
    ///
    /// [`DontCareInWord`](ChainError::DontCareInWord) if the word has a [`DONT_CARE`](Symbol::DONT_CARE).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn apply(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> Result<Nfa, ChainError> {
        self.apply_word(&to_keys(word))
    }

    fn apply_word(&self, word: &[Symbol]) -> Result<Nfa, ChainError> {
        let mut nfa = Nfa::with_states(1);
        let mut last = State::from(0);
        nfa.initial.insert(last);

        for &symbol in word {
            if symbol == Symbol::DONT_CARE {
                return Err(ChainError::DontCareInWord);
            }

            if symbol.is_epsilon() {
                continue;
            }

            let next = nfa.add_state();
            nfa.delta.insert(last, symbol, next);
            last = next;
        }

        nfa.finals.insert(last);

        for link in &self.links {
            nfa = image(&nfa, &link.automaton);
        }

        Ok(nfa)
    }
}

/// The composition of a part of a chain, see [`compose`](Chain::compose).
fn compose_links(links: &[Cow<'_, Nft>], minimization: ChainMinimization) -> Nft {
    let mut shrinking = Shrinking::new(minimization);
    let mut rest = links.iter();
    let first = rest.next().expect("a chain is not empty");
    let mut composition = Cow::Borrowed(&first.automaton);
    let mut levels = Cow::Borrowed(&first.levels);

    for (index, link) in rest.enumerate() {
        let link = &link.automaton;

        if index > 0
            && let Some(smaller) = shrinking.shrink_composition(&composition)
        {
            composition = Cow::Owned(smaller);
        }

        // Many small transducers compose faster than they are minimized. A minimal one pays off when the
        // composition multiplies the ways through both, which is likely only if both have a choice.
        let is_tried_first = minimization == ChainMinimization::Automatic
            && (composition.is_deterministic() || link.is_deterministic());

        let max_moves = composition.delta.num_transitions() + link.delta.num_transitions();

        let small = is_tried_first
            .then(|| compose_within(&composition, link, max_moves).ok())
            .flatten();

        let next = small.unwrap_or_else(|| {
            let left = (index == 0)
                .then(|| shrinking.shrink_link(&composition))
                .flatten();

            let right = shrinking.shrink_link(link);

            compose(
                left.as_ref().unwrap_or(&composition),
                right.as_ref().unwrap_or(link),
            )
        });

        composition = Cow::Owned(next.automaton);
        levels = Cow::Owned(next.levels);
    }

    let mut composition = Nft {
        automaton: composition.into_owned(),
        levels: levels.into_owned(),
    };

    if links.len() == 1 {
        composition.trim();
    }

    composition
}

fn has_dont_care(nfa: &Nfa) -> bool {
    let mut posts = nfa.delta.posts().iter();
    posts.any(|post| !post.dont_care_targets().is_empty())
}

/// The minimal deterministic automaton, where every state is on an accepting run, unless the subset construction finds
/// more than `max_macrostates` sets of states.
fn minimize(nfa: &Nfa, max_macrostates: usize) -> Result<Nfa, LimitReached> {
    let mut automaton = nfa.to_trimmed();

    if automaton.num_states() == 0 {
        return Ok(automaton.into_owned());
    }

    if !automaton.is_deterministic() {
        let mut num_macrostates = 0;

        let mut dfa = automaton.determinize_while(Determinization::over_symbols(), |_, _, _| {
            num_macrostates += 1;

            if num_macrostates <= max_macrostates {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        });

        if num_macrostates > max_macrostates {
            return Err(LimitReached);
        }

        dfa.trim();
        automaton = Cow::Owned(dfa);
    }

    let (minimal, _) = automaton
        .minimize_dfa()
        .expect("the subset construction gives a deterministic automaton");

    Ok(minimal)
}

/// The moves after which the search looks for useless states, beside one for every [`STATES_PER_MOVE`] states. Most
/// searches end sooner than these are found.
const MOVES_BEFORE_PRUNING: usize = 1024;
const STATES_PER_MOVE: usize = 16;

/// Whether no run goes through all transducers of a chain without jumps.
fn is_empty(links: &[&Nfa]) -> bool {
    is_empty_within(links, Budget::UNLIMITED).expect("there is no limit")
}

/// Why the search ends before it has seen everything.
enum Stop {
    AcceptingRun,
    LimitReached,
}

struct Link<'a> {
    /// The transitions of the transducer.
    nfa: &'a Nfa,
    /// Whether each state is on an accepting run of this transducer, if the search knows that some are not. It does not
    /// pass those.
    is_useful: Option<Vec<bool>>,
}

impl Link<'_> {
    #[inline]
    fn may_pass(&self, state: State) -> bool {
        self.is_useful
            .as_ref()
            .is_none_or(|is_useful| is_useful[state])
    }
}

/// The ways in which a transducer can move that are left to try.
struct Choices<'a> {
    /// The number of the transducer.
    index: usize,
    /// Its state before the move.
    source: State,
    /// The states after the symbol that it reads.
    inner: slice::Iter<'a, State>,
    /// The entries of the last one of them.
    outputs: slice::Iter<'a, Entry>,
    /// The symbol of the last entry, which the transducer writes, and the targets.
    written: Symbol,
    targets: slice::Iter<'a, State>,
}

impl<'a> Choices<'a> {
    fn new(index: usize, source: State, input: &'a Entry) -> Choices<'a> {
        Choices {
            index,
            source,
            inner: input.targets().iter(),
            outputs: [].iter(),
            written: Symbol::EPSILON,
            targets: [].iter(),
        }
    }

    /// What the transducer `link` writes next and its state after that.
    #[inline]
    fn next(&mut self, link: &Link<'a>) -> Option<(Symbol, State)> {
        loop {
            if let Some(&target) = self.targets.find(|&&target| link.may_pass(target)) {
                return Some((self.written, target));
            }

            if let Some(output) = self.outputs.next() {
                self.written = output.key();
                self.targets = output.targets().iter();
            } else {
                let inner = *self.inner.find(|&&inner| link.may_pass(inner))?;
                self.outputs = link.nfa.delta[inner].iter();
            }
        }
    }
}

/// A depth-first search through tuples with a state on level 0 for each transducer.
///
/// A move from one tuple to another one starts with a transducer that reads nothing from the one before it, or with the
/// first one, whatever it reads. Then the next one reads what this one writes, and so on up to one that writes nothing
/// or to the last one.
///
/// States that are on no accepting run of their transducer make the search longer, but they do not change its answer.
/// It looks for them once it takes long, and goes on without them.
struct Search<'a> {
    links: Vec<Link<'a>>,
    /// The tuple during a move.
    current: Vec<State>,
    /// The choices of the transducers that take part in the move, but not of the last one of them.
    choices: Vec<Choices<'a>>,
    /// The tuples that have been found.
    tuples: IndexSet<Box<[State]>, FxBuildHasher>,
    /// The numbers of the tuples whose moves have not been tried yet. The last one is the next.
    stack: Vec<usize>,
    num_moves: usize,
    budget: Budget,
    /// The limits from the time on when the search knows the useless states, until then.
    budget_after_pruning: Option<Budget>,
}

impl<'a> Search<'a> {
    fn new(links: &[&'a Nfa], budget: Budget) -> Search<'a> {
        let num_states = links.iter().map(|link| link.num_states()).sum::<usize>();
        let max_moves = MOVES_BEFORE_PRUNING + num_states / STATES_PER_MOVE;

        Search {
            links: links
                .iter()
                .map(|nfa| Link {
                    nfa,
                    is_useful: None,
                })
                .collect(),
            current: vec![State::default(); links.len()],
            choices: Vec::new(),
            tuples: IndexSet::default(),
            stack: Vec::new(),
            num_moves: 0,
            budget: Budget {
                moves: budget.moves.min(max_moves),
                ..budget
            },
            budget_after_pruning: Some(budget),
        }
    }

    fn run(mut self) -> ControlFlow<Stop> {
        self.start()?;

        while let Some(number) = self.stack.pop() {
            self.current.copy_from_slice(&self.tuples[number]);

            if !self.may_pass(&self.current) {
                continue;
            }

            let first = self.first_to_move();

            if first == 0 {
                let nfa = self.links[0].nfa;

                for entry in &nfa.delta[self.current[0]] {
                    self.move_links(0, entry)?;
                }
            }

            for index in first.max(1)..self.links.len() {
                if let Some(entry) = self.entry(index, Symbol::EPSILON) {
                    self.move_links(index, entry)?;
                }
            }
        }

        ControlFlow::Continue(())
    }

    /// The transducer with which the moves from the current tuple start at the earliest.
    ///
    /// One that is not in a final state and can read only [`EPSILON`](Symbol::EPSILON) has to move alone at some time.
    /// Until then no transducer before it can write a symbol, so that their moves can wait.
    fn first_to_move(&self) -> usize {
        self.links
            .iter()
            .zip(&self.current)
            .rposition(|(link, &state)| {
                let post = &link.nfa.delta[state];
                let must_move = matches!(&post[..], [entry] if entry.key().is_epsilon());

                must_move && !link.nfa.finals.contains(state)
            })
            .unwrap_or(0)
    }

    /// Visits all tuples of initial states.
    fn start(&mut self) -> ControlFlow<Stop> {
        let initial = |link: &Link<'a>| link.nfa.initial.iter();
        // The initial states that are left to choose for each of the first transducers.
        let mut choices = vec![initial(&self.links[0])];

        while let Some(states) = choices.last_mut() {
            let Some(&state) = states.next() else {
                choices.pop();
                continue;
            };

            let index = choices.len() - 1;

            if !self.links[index].may_pass(state) {
                continue;
            }

            self.count_move()?;
            self.current[index] = state;

            match self.links.get(index + 1) {
                Some(link) => choices.push(initial(link)),
                None => self.visit()?,
            }
        }

        ControlFlow::Continue(())
    }

    /// The transitions of a transducer from its current state under a symbol.
    fn entry(&self, index: usize, symbol: Symbol) -> Option<&'a Entry> {
        self.links[index].nfa.delta[self.current[index]].entry(symbol)
    }

    /// Moves the transducer number `first` over an entry and lets each next one read what the one before it writes, in
    /// all ways.
    fn move_links(&mut self, first: usize, input: &'a Entry) -> ControlFlow<Stop> {
        let mut choices = Choices::new(first, self.current[first], input);

        loop {
            let index = choices.index;

            let Some((written, target)) = choices.next(&self.links[index]) else {
                self.current[index] = choices.source;

                let Some(before) = self.choices.pop() else {
                    return ControlFlow::Continue(());
                };

                choices = before;

                continue;
            };

            self.count_move()?;
            self.current[index] = target;

            if written.is_epsilon() || index + 1 == self.links.len() {
                self.visit()?;
            } else if let Some(input) = self.entry(index + 1, written) {
                let next = Choices::new(index + 1, self.current[index + 1], input);
                self.choices.push(mem::replace(&mut choices, next));
            }
        }
    }

    fn count_move(&mut self) -> ControlFlow<Stop> {
        self.num_moves += 1;

        if self.num_moves > self.budget.moves {
            self.prune()
        } else {
            ControlFlow::Continue(())
        }
    }

    /// Whether every state of a tuple may be on an accepting run of its transducer.
    fn may_pass(&self, tuple: &[State]) -> bool {
        self.links
            .iter()
            .zip(tuple)
            .all(|(link, &state)| link.may_pass(state))
    }

    /// Looks for the useless states once the budget is used up, or stops if it has done so before.
    fn prune(&mut self) -> ControlFlow<Stop> {
        let Some(budget) = self.budget_after_pruning.take() else {
            return ControlFlow::Break(Stop::LimitReached);
        };

        for link in &mut self.links {
            let is_useful = link.nfa.useful_marks(&link.nfa.initial, &link.nfa.finals);

            link.is_useful = is_useful.contains(&false).then_some(is_useful);
        }

        let tuples = self.tuples.iter();
        let num_useless = tuples.filter(|tuple| !self.may_pass(tuple)).count();

        // The tuples that a search without the useless states does not find are free.
        self.budget = Budget {
            tuples: budget.tuples.saturating_add(num_useless),
            ..budget
        };

        if self.tuples.len() > self.budget.tuples {
            ControlFlow::Break(Stop::LimitReached)
        } else {
            ControlFlow::Continue(())
        }
    }

    /// Remembers the current tuple if it is new.
    fn visit(&mut self) -> ControlFlow<Stop> {
        // The move during which the search was pruned can have started in useless states.
        if !self.may_pass(&self.current) {
            return ControlFlow::Continue(());
        }

        if self.tuples.contains(&self.current[..]) {
            return ControlFlow::Continue(());
        }

        self.stack.push(self.tuples.len());
        self.tuples.insert(self.current[..].into());

        if self
            .links
            .iter()
            .zip(&self.current)
            .all(|(link, &state)| link.nfa.finals.contains(state))
        {
            ControlFlow::Break(Stop::AcceptingRun)
        } else if self.tuples.len() > self.budget.tuples {
            self.prune()
        } else {
            ControlFlow::Continue(())
        }
    }
}

/// The same as [`is_empty`], or that it takes too long to say.
fn is_empty_within(links: &[&Nfa], budget: Budget) -> Result<bool, LimitReached> {
    match Search::new(links, budget).run() {
        ControlFlow::Continue(()) => Ok(true),
        ControlFlow::Break(Stop::AcceptingRun) => Ok(false),
        ControlFlow::Break(Stop::LimitReached) => Err(LimitReached),
    }
}

/// A round with more moves drops the repeated ones when it ends, since there can be many times more of them.
const LARGE_ROUND: usize = 64;

/// States of both transducers on level 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Pair {
    left: State,
    right: State,
    /// Whether the last move was one of the left transducer alone, after which the right one does not move alone.
    ///
    /// The order of such moves does not matter, so the right transducer moves first. Where it cannot move alone, this
    /// is false, as it makes no difference.
    has_left_moved_alone: bool,
}

/// What can happen at a pair.
struct Turn<'a> {
    pair: Pair,
    /// The entries of the right state under letters.
    right_letters: &'a [Entry],
    /// The states that the right one reaches under `EPSILON`.
    right_epsilon: &'a [State],
    /// Whether the right state is not final and has only transitions under `EPSILON`. Nothing that the left transducer
    /// does before the right one moves alone helps.
    must_right_move: bool,
}

impl<'a> Turn<'a> {
    fn new(pair: Pair, right: &'a Nfa) -> Turn<'a> {
        let (right_letters, right_epsilon) = split_epsilon(&right.delta[pair.right]);

        Turn {
            pair,
            right_letters,
            right_epsilon,
            must_right_move: right_letters.is_empty()
                && !right_epsilon.is_empty()
                && !right.finals.contains(pair.right),
        }
    }
}

/// The moves of a pair under the same symbol that the result reads.
///
/// With two tapes, all of them leave the same state between the tapes.
#[derive(Clone, Debug)]
struct Round {
    /// The number of the pair.
    source: State,
    input: Symbol,
    /// The place of the moves in the list of all moves.
    moves: Range<usize>,
}

/// The pairs and moves that were found so far.
///
/// Often most of them are on no accepting run. So they stay in plain lists until the end, and only the others get
/// states and transitions.
struct ChainComposer<'a> {
    left: &'a Nfa,
    right: &'a Nfa,
    /// The number of tapes of the result. With one tape, there are no states between the tapes.
    num_tapes: usize,
    /// The numbers of the pairs.
    pairs: FxHashMap<Pair, State>,
    /// The pairs whose turn has not come yet. The last one is the next.
    stack: Vec<(Pair, State)>,
    initial: SparseSet,
    finals: SparseSet,
    /// What the result writes and the number of the next pair for every move.
    moves: Vec<(Symbol, State)>,
    /// The rounds that have ended. Those of one pair follow each other.
    rounds: Vec<Round>,
    /// The first move of the current round.
    round_start: usize,
    /// The number of moves that were found again in the same round.
    num_repeated_moves: usize,
    /// With more moves, no more are added, as the result is not wanted any more.
    max_moves: usize,
}

impl<'a> ChainComposer<'a> {
    fn new(left: &'a Nfa, right: &'a Nfa, num_tapes: usize, max_moves: usize) -> ChainComposer<'a> {
        ChainComposer {
            left,
            right,
            num_tapes,
            pairs: FxHashMap::default(),
            stack: Vec::new(),
            initial: SparseSet::new(),
            finals: SparseSet::new(),
            moves: Vec::new(),
            rounds: Vec::new(),
            round_start: 0,
            num_repeated_moves: 0,
            max_moves,
        }
    }

    /// Finds all pairs and their moves, or stops if there are too many moves.
    fn find_moves(&mut self) {
        for &left in &self.left.initial {
            for &right in &self.right.initial {
                let state = self.state_of(left, right, false);
                self.initial.insert(state);
            }
        }

        while !self.has_too_many_moves()
            && let Some((pair, number)) = self.stack.pop()
        {
            self.expand(pair, number);
        }
    }

    fn has_too_many_moves(&self) -> bool {
        self.moves.len() + self.num_repeated_moves > self.max_moves
    }

    /// Adds the moves of a pair.
    fn expand(&mut self, pair: Pair, number: State) {
        let left = self.left;
        let right = self.right;

        if left.finals.contains(pair.left) && right.finals.contains(pair.right) {
            self.finals.insert(number);
        }

        let turn = Turn::new(pair, right);

        if !turn.must_right_move {
            self.start_left(&left.delta[pair.left], &turn, number);
        }

        self.move_right(&turn);
        self.end_round(number, Symbol::EPSILON);
    }

    /// Moves the left transducer in all ways, but leaves the round under `EPSILON` open for the right one.
    fn start_left(&mut self, post: &Post, turn: &Turn<'_>, number: State) {
        if self.num_tapes == 1 {
            self.move_left(post, turn);
            return;
        }

        let left = self.left;

        for entry in post {
            for &inner in entry.targets() {
                self.move_left(&left.delta[inner], turn);
            }

            if !entry.key().is_epsilon() {
                self.end_round(number, entry.key());
            }
        }
    }

    /// The state of a pair, a new one if the pair is new.
    #[inline]
    fn state_of(&mut self, left: State, right: State, has_left_moved_alone: bool) -> State {
        let pair = Pair {
            left,
            right,
            has_left_moved_alone,
        };

        let next = State::from_index(self.pairs.len());
        let state = *self.pairs.entry(pair).or_insert(next);

        if state == next {
            self.stack.push((pair, state));
        }

        state
    }

    /// Moves the left transducer over the entries with what it writes, and the right one with it if this is a letter.
    fn move_left(&mut self, outputs: &Post, turn: &Turn<'_>) {
        let (letters, epsilon) = split_epsilon(outputs);

        for &left in epsilon {
            let target = self.state_of(left, turn.pair.right, !turn.right_epsilon.is_empty());
            self.moves.push((Symbol::EPSILON, target));
        }

        // Most states write one letter, for which a walk over the other entries is slower than a search.
        let right_letters = match letters {
            [output] => turn
                .right_letters
                .binary_search_by_key(&output.key(), Entry::key)
                .map_or(&[] as &[_], |index| &turn.right_letters[index..=index]),
            _ => turn.right_letters,
        };

        for (output, input) in Common::new(letters, right_letters) {
            for &left in output.targets() {
                if self.has_too_many_moves() {
                    return;
                }

                for &inner in input.targets() {
                    self.write(left, inner);
                }
            }
        }
    }

    /// Moves the right transducer alone if it can.
    fn move_right(&mut self, turn: &Turn<'_>) {
        if !turn.pair.has_left_moved_alone {
            for &inner in turn.right_epsilon {
                self.write(turn.pair.left, inner);
            }
        }
    }

    /// Moves the right transducer from its state between the tapes.
    #[inline]
    fn write(&mut self, left: State, right_inner: State) {
        for output in &self.right.delta[right_inner] {
            for &right in output.targets() {
                let target = self.state_of(left, right, false);
                self.moves.push((output.key(), target));
            }
        }
    }

    /// Makes the moves since the last round a round of the pair `source` that reads `input`.
    fn end_round(&mut self, source: State, input: Symbol) {
        if self.moves.len() == self.round_start {
            return;
        }

        if self.moves.len() - self.round_start > LARGE_ROUND {
            self.drop_repeated_moves();
        }

        self.rounds.push(Round {
            source,
            input,
            moves: self.round_start..self.moves.len(),
        });

        self.round_start = self.moves.len();
    }

    /// Keeps one of the same moves in the current round. Few rounds need it, so it stays out of the loops.
    #[inline(never)]
    fn drop_repeated_moves(&mut self) {
        let mut moves = self.moves.split_off(self.round_start);
        let num_moves = moves.len();
        moves.sort_unstable();
        moves.dedup();

        self.num_repeated_moves += num_moves - moves.len();
        self.moves.append(&mut moves);
    }

    /// The result with the pairs and rounds from which a run can reach a final pair. The states between the tapes come
    /// after those for the pairs.
    ///
    /// The limit on their number is for all states that were found, even for those on no accepting run.
    fn build(mut self) -> Nft {
        let num_inner = if self.num_tapes == 1 {
            0
        } else {
            self.rounds.len()
        };

        State::assert_states(self.pairs.len() + num_inner);

        let states = Renaming::keeping(&self.useful_pairs());
        let posts = self.posts(&states);

        for set in [&mut self.initial, &mut self.finals] {
            set.filter_map(|pair| states.get(pair));
        }

        let num_pairs = states.num_new_states();
        let levels = iter::repeat_n(Level::ZERO, num_pairs)
            .chain(iter::repeat_n(Level::new(1), posts.len() - num_pairs));

        Nft {
            levels: Levels::new(self.num_tapes, levels),
            automaton: Nfa {
                delta: Delta::from_posts(posts),
                initial: self.initial,
                finals: self.finals,
            },
        }
    }

    /// For every pair, whether a run from it can reach a final one. All of them can be reached.
    fn useful_pairs(&self) -> Vec<bool> {
        let edges = self.rounds.iter().flat_map(|round| {
            let moves = self.moves[round.moves.clone()].iter();
            moves.map(|&(_, target)| (round.source, target))
        });

        Predecessors::of_edges(self.pairs.len(), edges).reaching(&self.finals)
    }

    /// The posts of the states for the pairs that `states` keeps, and then those of the states between the tapes.
    fn posts(&self, states: &Renaming) -> Vec<Post> {
        let mut posts = vec![Post::new(); states.num_new_states()];
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut targets = Vec::new();

        for rounds in self.rounds.chunk_by(|a, b| a.source == b.source) {
            let Some(source) = states.get(rounds[0].source) else {
                continue;
            };

            for round in rounds {
                let moves = self.moves[round.moves.clone()].iter();
                outputs.extend(
                    moves.filter_map(|&(output, target)| Some((output, states.get(target)?))),
                );

                if outputs.is_empty() {
                    continue;
                }

                // The same move can come many times.
                outputs.sort_unstable();
                let post = Post::from_sorted_moves_with(&outputs, &mut targets);
                outputs.clear();

                if self.num_tapes == 1 {
                    posts[source] = post;
                } else {
                    inputs.push((round.input, State::from_index(posts.len())));
                    posts.push(post);
                }
            }

            if self.num_tapes == 2 {
                posts[source] = Post::from_sorted_moves_with(&inputs, &mut targets);
                inputs.clear();
            }
        }

        posts
    }
}

/// The composition of the transducers with these automata, which have two tapes, no jumps and no `DONT_CARE`. Every
/// state is on an accepting run.
///
/// Its states are pairs of states on level 0 and states between two tapes. A move is a way through both transducers
/// from a pair to a pair.
fn compose(left: &Nfa, right: &Nfa) -> Nft {
    let mut composer = ChainComposer::new(left, right, 2, usize::MAX);
    composer.find_moves();

    composer.build()
}

/// The same [composition](compose), unless it takes more than `max_moves` moves.
fn compose_within(left: &Nfa, right: &Nfa, max_moves: usize) -> Result<Nft, LimitReached> {
    let mut composer = ChainComposer::new(left, right, 2, max_moves);
    composer.find_moves();

    if composer.has_too_many_moves() {
        Err(LimitReached)
    } else {
        Ok(composer.build())
    }
}

/// The automaton for all words that the transducer with the automaton `right` can write if it reads a word of `left`.
/// Every state is on an accepting run.
fn image(left: &Nfa, right: &Nfa) -> Nfa {
    let mut composer = ChainComposer::new(left, right, 1, usize::MAX);
    composer.find_moves();

    composer.build().automaton
}

/// The entries of a post under letters, and the targets under `EPSILON`.
fn split_epsilon(post: &Post) -> (&[Entry], &[State]) {
    match post.split_last() {
        Some((last, letters)) if last.key().is_epsilon() => (letters, last.targets()),
        _ => (post, &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The automaton of a transducer with rounds between states on level 0, from the first one of them to `last`.
    fn transducer(num_outer: u16, rounds: impl IntoIterator<Item = (u16, u16)>, last: u16) -> Nfa {
        let letter = Symbol::new(0);
        let mut automaton = Nfa::with_states(num_outer as usize);

        for (source, target) in rounds {
            let inner = automaton.add_state();
            automaton.delta.insert(source, letter, inner);
            automaton.delta.insert(inner, letter, target);
        }

        automaton.initial.insert(0);
        automaton.finals.insert(last);

        automaton
    }

    #[test]
    fn budgets() {
        const LEN: u16 = 50;

        let is_empty = |links: [&Nfa; 2], tuples, moves| {
            let budget = Budget { tuples, moves };
            is_empty_within(&links, budget).ok()
        };

        let path = transducer(LEN + 1, (0..LEN).map(|state| (state, state + 1)), LEN);
        let odd = transducer(2, [(0, 1), (1, 0)], 1);
        assert_eq!(is_empty([&path, &odd], 1000, 1000), Some(true));
        assert_eq!(is_empty([&path, &odd], 5, 1000), None);
        assert_eq!(is_empty([&path, &odd], 1000, 5), None);

        // The limits are not for tuples with useless states.
        let dead_ends = transducer(LEN + 2, (1..=LEN).map(|state| (0, state)), LEN + 1);
        assert_eq!(is_empty([&dead_ends, &odd], 5, 1000), Some(true));
    }

    /// Two rounds have the same move once for each of 100 letters, and all of them count.
    #[test]
    fn most_moves() {
        let symbols = (0..100).map(Symbol::new);
        let [outer, first, second] = [0, 1, 2].map(State::from);

        let mut left = Nfa::new();
        left.delta.insert(outer, 0_u32, first);
        left.delta.insert(outer, 1_u32, second);

        let mut right = Nfa::new();
        right.delta.insert(first, 0_u32, outer);

        for symbol in symbols {
            left.delta.insert(first, symbol, outer);
            left.delta.insert(second, symbol, outer);
            right.delta.insert(outer, symbol, first);
        }

        for automaton in [&mut left, &mut right] {
            automaton.initial.insert(outer);
            automaton.finals.insert(outer);
        }

        let composition = compose_within(&left, &right, 200).unwrap();
        assert_eq!(composition.num_states(), 3);
        assert!(compose_within(&left, &right, 199).is_err());
    }
}
