//! Property tests that check every operation of transducers against a direct simulation of a small random transducer, on
//! all tuples of words of length at most `MAX_LEN` over the symbols `0..NUM_SYMBOLS`.

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;

use mata::nft::{Composition, DontCare, TapeWords};
use mata::{Level, Levels, Nfa, Nft, Symbol};
use proptest::prelude::*;

use common::{NUM_SYMBOLS, config, sigma, state, words};

const MAX_STATES: usize = 4;
const MAX_LEN: usize = 2;

/// A symbol of one tape in a transducer transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Read {
    Symbol(u32),
    Epsilon,
    Any,
}

impl Read {
    fn symbol(self) -> Symbol {
        match self {
            Read::Symbol(value) => Symbol::new(value),
            Read::Epsilon => Symbol::EPSILON,
            Read::Any => Symbol::DONT_CARE,
        }
    }
}

/// A small transducer in plain Rust, with which the results of Mata are compared.
#[derive(Clone, Debug)]
struct Model {
    num_levels: usize,
    num_states: usize,
    transitions: Vec<(usize, Vec<Read>, usize)>,
    /// Single edges between states on level 0, which read their symbol on every tape.
    jumps: Vec<(usize, u32, usize)>,
    /// Chains of edges from a state on level 0 that stop before they get back to level 0, so they accept nothing.
    dead_ends: Vec<(usize, Vec<Read>)>,
    initial: Vec<usize>,
    accepting: Vec<usize>,
}

impl Model {
    /// The transitions together with the jumps, written as ordinary transitions.
    fn all_transitions(&self) -> Vec<(usize, Vec<Read>, usize)> {
        let jumps = self.jumps.iter().map(|&(source, symbol, target)| {
            (source, vec![Read::Symbol(symbol); self.num_levels], target)
        });

        self.transitions.iter().cloned().chain(jumps).collect()
    }

    /// The `.mata` text of the transducer, with the inner states of each transition spelled out and each
    /// jump as a single edge.
    fn to_mata(&self) -> String {
        let name = |read: Read| match read {
            Read::Symbol(s) => s.to_string(),
            Read::Epsilon => "<eps>".to_owned(),
            Read::Any => "<dntcr>".to_owned(),
        };

        let mut levels = (0..self.num_states)
            .map(|q| format!("q{q}:0"))
            .collect::<Vec<_>>();

        let mut edges = Vec::new();
        let mut next = self.num_states;

        for (source, reads, target) in &self.transitions {
            let mut from = *source;

            for (level, read) in reads.iter().enumerate() {
                let to = if level + 1 == reads.len() {
                    *target
                } else {
                    levels.push(format!("q{next}:{}", level + 1));
                    next += 1;

                    next - 1
                };

                edges.push(format!("q{from} {} q{to}", name(*read)));
                from = to;
            }
        }

        for (source, symbol, target) in &self.jumps {
            edges.push(format!("q{source} {symbol} q{target}"));
        }

        for (source, reads) in &self.dead_ends {
            let mut from = *source;

            for (level, read) in reads.iter().enumerate() {
                levels.push(format!("q{next}:{}", level + 1));
                edges.push(format!("q{from} {} q{next}", name(*read)));
                from = next;
                next += 1;
            }
        }

        let list = |states: &[usize]| {
            states.iter().fold(String::new(), |mut list, state| {
                write!(list, " q{state}").expect("writing to a String cannot fail");
                list
            })
        };
        format!(
            "@NFT-explicit\n%Alphabet-auto\n%Initial{}\n%Final{}\n%Levels {}\n%LevelsNum {}\n{}\n",
            list(&self.initial),
            list(&self.accepting),
            levels.join(" "),
            self.num_levels,
            edges.join("\n")
        )
    }

    /// Whether the tuple `words` is in the relation.
    fn accepts(&self, words: &[Vec<u32>]) -> bool {
        let words = words.iter().map(|word| Some(&**word)).collect::<Vec<_>>();
        self.accepts_projected(&words)
    }

    /// Whether some tuple is accepted whose tape `i` is `words[i]`, or anything where `words[i]` is `None`.
    ///
    /// It searches the pairs of a state and the positions on the tapes.
    fn accepts_projected(&self, words: &[Option<&[u32]>]) -> bool {
        let mut seen = BTreeSet::new();

        let mut queue = self
            .initial
            .iter()
            .map(|&state| (state, vec![0; self.num_levels]))
            .collect::<VecDeque<_>>();

        while let Some((state, positions)) = queue.pop_front() {
            if !seen.insert((state, positions.clone())) {
                continue;
            }

            let done = positions
                .iter()
                .zip(words)
                .all(|(&p, w)| w.is_none_or(|w| p == w.len()));

            if self.accepting.contains(&state) && done {
                return true;
            }

            for (source, reads, target) in &self.all_transitions() {
                if *source != state {
                    continue;
                }

                let mut next = positions.clone();
                let fits = reads.iter().enumerate().all(|(tape, read)| {
                    let Some(word) = words[tape] else {
                        return true;
                    };

                    match read {
                        Read::Epsilon => true,
                        Read::Symbol(s) => {
                            next[tape] += 1;
                            word.get(positions[tape]) == Some(s)
                        }
                        Read::Any => {
                            next[tape] += 1;
                            positions[tape] < word.len()
                        }
                    }
                });
                if fits {
                    queue.push_back((*target, next));
                }
            }
        }

        false
    }

    fn to_nft(&self) -> Nft {
        if !self.jumps.is_empty() || !self.dead_ends.is_empty() {
            let text = self.to_mata();

            return text
                .parse()
                .unwrap_or_else(|error| panic!("{error}\n{text}"));
        }

        let mut nfa = Nfa::with_states(self.num_states);
        nfa.initial = self.initial.iter().copied().map(state).collect();
        nfa.finals = self.accepting.iter().copied().map(state).collect();
        let levels = Levels::new(self.num_levels, vec![Level::ZERO; self.num_states]);
        let mut nft = Nft::new(nfa, levels).unwrap();

        for (source, reads, target) in &self.transitions {
            let symbols = reads.iter().map(|read| read.symbol()).collect::<Vec<_>>();

            nft.insert_transition(state(*source), &symbols, state(*target))
                .unwrap();
        }

        nft
    }
}

/// Whether (`input`, `output`) is in the composition of the relations `left` and `right` with two levels, so whether
/// (`input`, `middle`) is in `left` and (`middle`, `output`) in `right` for some word `middle`.
///
/// It searches the tuples of a state of each model and a position in `input` and in `output`. Steps that read nothing of
/// `middle` move alone, and the others move together. `DONT_CARE` can also read nothing there.
fn composed_accepts(left: &Model, right: &Model, input: &[u32], output: &[u32]) -> bool {
    let matches = |left_read: Read, right_read: Read| match (left_read, right_read) {
        (Read::Symbol(left_symbol), Read::Symbol(right_symbol)) => left_symbol == right_symbol,
        _ => left_read == Read::Any || right_read == Read::Any || left_read == right_read,
    };
    let reads = |read: Read, word: &[u32], position: usize| match read {
        Read::Epsilon => Some(position),
        Read::Symbol(symbol) => (word.get(position) == Some(&symbol)).then_some(position + 1),
        Read::Any => (position < word.len()).then_some(position + 1),
    };
    let left_transitions = left.all_transitions();
    let right_transitions = right.all_transitions();
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();

    for &left_state in &left.initial {
        for &right_state in &right.initial {
            queue.push_back((left_state, right_state, 0, 0));
        }
    }

    while let Some(config @ (left_state, right_state, in_pos, out_pos)) = queue.pop_front() {
        if !seen.insert(config) {
            continue;
        }

        if left.accepting.contains(&left_state)
            && right.accepting.contains(&right_state)
            && in_pos == input.len()
            && out_pos == output.len()
        {
            return true;
        }

        for (source, left_reads, target) in &left_transitions {
            if *source != left_state {
                continue;
            }

            let Some(next_in) = reads(left_reads[0], input, in_pos) else {
                continue;
            };

            if matches!(left_reads[1], Read::Epsilon | Read::Any) {
                queue.push_back((*target, right_state, next_in, out_pos));
            }

            for (right_source, right_reads, right_target) in &right_transitions {
                if *right_source != right_state || !matches(left_reads[1], right_reads[0]) {
                    continue;
                }

                if let Some(next_out) = reads(right_reads[1], output, out_pos) {
                    queue.push_back((*target, *right_target, next_in, next_out));
                }
            }
        }

        for (source, right_reads, target) in &right_transitions {
            if *source == right_state
                && matches!(right_reads[0], Read::Epsilon | Read::Any)
                && let Some(next_out) = reads(right_reads[1], output, out_pos)
            {
                queue.push_back((left_state, *target, in_pos, next_out));
            }
        }
    }

    false
}

fn read(epsilon: bool, any: bool) -> BoxedStrategy<Read> {
    let symbol = (0..NUM_SYMBOLS).prop_map(Read::Symbol);

    match (epsilon, any) {
        (false, false) => symbol.boxed(),
        (true, false) => prop_oneof![4 => symbol, 1 => Just(Read::Epsilon)].boxed(),
        (false, true) => prop_oneof![6 => symbol, 1 => Just(Read::Any)].boxed(),
        (true, true) => {
            prop_oneof![6 => symbol, 2 => Just(Read::Epsilon), 1 => Just(Read::Any)].boxed()
        }
    }
}

fn model_with(
    levels: usize,
    epsilon: bool,
    any: bool,
    jumps: bool,
) -> impl Strategy<Value = Model> {
    (1..=MAX_STATES).prop_flat_map(move |n| {
        let states = (0..n).collect::<Vec<_>>();
        let max_jumps = if jumps { n } else { 0 };
        // A dead end stops before the last level, so it needs two levels.
        let max_dead_ends = if levels > 1 { 2 } else { 0 };
        (
            proptest::collection::vec(
                (
                    0..n,
                    proptest::collection::vec(read(epsilon, any), levels),
                    0..n,
                ),
                0..=2 * n + 1,
            ),
            proptest::collection::vec((0..n, 0..NUM_SYMBOLS, 0..n), 0..=max_jumps),
            proptest::collection::vec(
                (
                    0..n,
                    proptest::collection::vec(read(epsilon, any), 1..levels.max(2)),
                ),
                0..=max_dead_ends,
            ),
            proptest::sample::subsequence(states.clone(), 1..=n),
            proptest::sample::subsequence(states, 0..=n),
        )
            .prop_map(
                move |(transitions, jumps, dead_ends, initial, accepting)| Model {
                    num_levels: levels,
                    num_states: n,
                    transitions,
                    jumps,
                    dead_ends,
                    initial,
                    accepting,
                },
            )
    })
}

/// Transducers with epsilon, `DONT_CARE` and (sometimes) jumps.
fn model(levels: usize) -> impl Strategy<Value = Model> {
    prop_oneof![
        model_with(levels, true, true, false),
        model_with(levels, true, true, true)
    ]
}

/// Every tuple of `levels` words of length at most `MAX_LEN`.
fn tuples(levels: usize) -> Vec<Vec<Vec<u32>>> {
    let mut all = vec![vec![]];

    for _ in 0..levels {
        all = all
            .into_iter()
            .flat_map(|prefix: Vec<Vec<u32>>| {
                words(MAX_LEN).into_iter().map(move |w| {
                    let mut longer = prefix.clone();
                    longer.push(w);

                    longer
                })
            })
            .collect();
    }

    all
}

fn symbols(words: &[Vec<u32>]) -> Vec<Vec<Symbol>> {
    words
        .iter()
        .map(|w| w.iter().copied().map(Symbol::new).collect())
        .collect()
}

fn accepts(nft: &Nft, words: &[Vec<u32>]) -> bool {
    let words = symbols(words);
    let tapes = (0..).map(Level::new).zip(&words);

    nft.accepts_with(&tapes.fold(TapeWords::new(), |tapes, (level, word)| {
        tapes.with_word(level, word)
    }))
}

/// Asserts that `nft` accepts exactly the tuples (up to `MAX_LEN`) for which `expected` holds.
fn assert_relation(nft: &Nft, expected: impl Fn(&[Vec<u32>]) -> bool, what: &str) {
    assert_eq!(nft.check_levels(), Ok(()), "{what}");

    for tuple in tuples(nft.levels().num_levels()) {
        assert_eq!(
            accepts(nft, &tuple),
            expected(&tuple),
            "{what} on {tuple:?}\n{nft:?}"
        );
    }
}

/// Asserts that every tuple (up to `MAX_LEN`) that `nft` accepts satisfies `expected`.
fn assert_relation_within(nft: &Nft, expected: impl Fn(&[Vec<u32>]) -> bool, what: &str) {
    assert_eq!(nft.check_levels(), Ok(()), "{what}");

    for tuple in tuples(nft.levels().num_levels()) {
        if accepts(nft, &tuple) {
            assert!(expected(&tuple), "{what}: unexpected {tuple:?}\n{nft:?}");
        }
    }
}

proptest! {
    #![proptest_config(config(128))]

    #[test]
    fn membership(m in (1usize..=3).prop_flat_map(model)) {
        let nft = m.to_nft();
        prop_assert_eq!(nft.levels().num_levels(), m.num_levels);
        assert_relation(&nft, |t| m.accepts(t), "membership");
        let mut trimmed = nft.clone();
        trimmed.trim();
        assert_relation(&trimmed, |t| m.accepts(t), "trim");
        prop_assert!(nft.is_equivalent_to(&nft.clone())?);
    }

    #[test]
    fn union_and_concat(
        (a, b) in (1usize..=2).prop_flat_map(|levels| (model(levels), model(levels)))
    ) {
        let x = a.to_nft();
        let y = b.to_nft();
        let union = x.union(&y)?;
        assert_relation(&union, |t| a.accepts(t) || b.accepts(t), "union");
        prop_assert!(x.is_included_in(&union)?);
        assert_relation(&x.concat(&y)?, |t| {
            // Some split of every tape into a prefix for `a` and a suffix for `b`.
            let mut choice = vec![0; t.len()];

            loop {
                let (left, right): (Vec<Vec<u32>>, Vec<Vec<u32>>) = t
                    .iter()
                    .zip(&choice)
                    .map(|(w, &i)| (w[..i].to_vec(), w[i..].to_vec()))
                    .unzip();

                if a.accepts(&left) && b.accepts(&right) {
                    return true;
                }

                let mut tape = 0;

                loop {
                    if tape == t.len() {
                        return false;
                    }

                    choice[tape] += 1;
                    if choice[tape] <= t[tape].len() {
                        break;
                    }

                    choice[tape] = 0;
                    tape += 1;
                }
            }
        }, "concat");
    }

    #[test]
    fn intersection(
        (a, b) in (1usize..=2).prop_flat_map(|levels| (model(levels), model(levels)))
    ) {
        let x = a.to_nft();
        let y = b.to_nft();
        let both = x.intersection(&y)?.automaton;
        // Cross-level epsilon stays unpaired, so in general the product accepts a subset of the intersection.
        assert_relation_within(&both, |t| a.accepts(t) && b.accepts(t), "intersection");
    }

    #[test]
    fn intersection_of_length_preserving(
        (a, b) in (1usize..=2).prop_flat_map(|levels| (model_with(levels, false, false, false), model_with(levels, false, false, false)))
    ) {
        let x = a.to_nft();
        let y = b.to_nft();
        let both = x.intersection(&y)?.automaton;
        assert_relation(&both, |t| a.accepts(t) && b.accepts(t), "intersection");
        // Without epsilon, the product synchronizes the encodings, so the inclusion of the encodings holds too. With
        // epsilon it need not hold, as one operand can read an epsilon that the encoding of the other lacks.
        prop_assert!(both.is_included_in(&x)? && both.is_included_in(&y)?);
    }

    #[test]
    fn inclusion_of_length_preserving(
        (a, b) in (1usize..=2).prop_flat_map(|levels| (model_with(levels, false, true, true), model_with(levels, false, true, true)))
    ) {
        // Without epsilon, inclusion of the relations is inclusion of the encodings, with DONT_CARE spelled
        // out as the used symbols and one unused symbol.
        let x = a.to_nft();
        let y = b.to_nft();
        let symbols = (0..=NUM_SYMBOLS).map(Symbol::new).collect::<Vec<_>>();

        let [x_nfa, y_nfa] = [&x, &y].map(|nft| {
            let mut unwound = nft.clone();
            unwound.unwind_jumps(DontCare::Replace(&symbols));

            unwound.into_parts().0
        });

        let included = x.is_included_in(&y)?;
        prop_assert_eq!(included, x_nfa.is_included_in(&y_nfa));
        prop_assert_eq!(x.is_equivalent_to(&y)?, x_nfa.is_equivalent_to(&y_nfa));

        if included {
            for tuple in tuples(a.num_levels) {
                prop_assert!(!a.accepts(&tuple) || b.accepts(&tuple), "{:?}", tuple);
            }
        }
    }

    #[test]
    fn invert_levels(m in (1usize..=3).prop_flat_map(model)) {
        let nft = m.to_nft();
        let inverted = nft.inverted();
        assert_relation(&inverted, |t| {
            let reversed = t.iter().rev().cloned().collect::<Vec<_>>();
            m.accepts(&reversed)
        }, "invert_levels");
        prop_assert!(inverted.inverted().is_equivalent_to(&nft)?);
    }

    #[test]
    fn compose(a in model(2), b in model(2)) {
        let x = a.to_nft();
        let y = b.to_nft();
        let composed = x.compose(&y)?;
        prop_assert_eq!(composed.levels().num_levels(), 2);
        assert_relation(&composed, |t| composed_accepts(&a, &b, &t[0], &t[1]), "compose");
    }

    #[test]
    fn compose_with_kept_levels(a in model_with(2, true, false, true), b in model_with(2, true, false, true)) {
        let composition = Composition { keeps_levels: true, ..Default::default() };
        let kept = a.to_nft().compose_with(&b.to_nft(), composition)?;
        prop_assert_eq!(kept.levels().num_levels(), 3);
        assert_relation(&kept, |t| a.accepts(&t[..2]) && b.accepts(&t[1..]), "compose_with");
    }

    #[test]
    fn apply_and_project(m in model(2)) {
        let nft = m.to_nft();
        let all_words = Nft::from_nfa(&Nfa::sigma_star(sigma()), 1, None)?;
        let [input, output] = [0, 1].map(Level::new);
        let read_on = |level| all_words.compose_with(&nft, Composition::new(&[Level::ZERO], &[level]));
        let image = read_on(input)?;
        prop_assert_eq!(image.levels().num_levels(), 1);
        let preimage = read_on(output)?;
        let projected = nft.project_out([input])?;
        prop_assert_eq!(projected.levels().num_levels(), 1);
        let kept = nft.project_to([output])?;

        for v in words(MAX_LEN) {
            let tuple = [v.clone()];
            let on_output = m.accepts_projected(&[None, Some(&v)]);
            let on_input = m.accepts_projected(&[Some(&v), None]);
            prop_assert_eq!(accepts(&image, &tuple), on_output, "image on {:?}", v);
            prop_assert_eq!(accepts(&projected, &tuple), on_output, "project_out on {:?}", v);
            prop_assert_eq!(accepts(&kept, &tuple), on_output, "project_to on {:?}", v);
            prop_assert_eq!(accepts(&preimage, &tuple), on_input, "preimage on {:?}", v);
        }
    }

    #[test]
    fn restriction_to_all_words(m in model_with(2, true, false, true)) {
        let all_words = Nft::from_nfa(&Nfa::sigma_star(sigma()), 1, None)?;
        let composition = Composition { keeps_levels: true, ..Composition::new(&[Level::ZERO], &[Level::ZERO]) };
        let restricted = all_words.compose_with(&m.to_nft(), composition)?;
        assert_relation(&restricted, |t| m.accepts(t), "restricted to all words");
    }

    #[test]
    fn identity_and_empty_word(levels in 1usize..=3) {
        let nfa = Nfa {
            delta: [(0, 0u32, 1), (1, 1, 1)].into(),
            initial: [0].into(),
            finals: [1].into(),
        };

        let identity = Nft::from_nfa(&nfa, levels, None)?;
        assert_relation(&identity, |t| t.iter().all(|w| w == &t[0]) && nfa.accepts(t[0].iter().copied().map(Symbol::new)), "from_nfa");

        let identity = Nft::identity(sigma(), levels)?;
        assert_relation(&identity, |t| t.iter().all(|w| w == &t[0]), "identity");
        let empty = Nft::empty_word(levels)?;
        assert_relation(&empty, |t| t.iter().all(Vec::is_empty), "empty_word");
    }

    #[test]
    fn text_round_trip(m in (1usize..=3).prop_flat_map(model)) {
        let nft = m.to_nft();
        let text = nft.to_string();
        let parsed = text.parse::<Nft>()?;
        prop_assert_eq!(parsed.levels().num_levels(), nft.levels().num_levels());
        assert_relation(&parsed, |t| m.accepts(t), &format!("parsed\n{text}"));
    }

    #[test]
    fn nfa_of_a_transducer(m in model_with(2, false, false, true)) {
        let mut nft = m.to_nft();
        nft.unwind_jumps(DontCare::Keep);
        let nfa = nft.automaton();

        for t in tuples(2) {
            if t[0].len() != t[1].len() {
                continue;
            }

            let interleaved = t[0].iter().zip(&t[1]).flat_map(|(&x, &y)| [x, y]).map(Symbol::new).collect::<Vec<_>>();
            prop_assert_eq!(nfa.accepts(&interleaved), m.accepts(&t), "{:?}", t);
        }
    }
}

proptest! {
    #![proptest_config(config(128))]

    #[test]
    fn determinize_remove_epsilon_reverse(m in (1usize..=3).prop_flat_map(model)) {
        let nft = m.to_nft();
        assert_relation(&nft.determinize(), |t| m.accepts(t), "determinize");
        let mut without_epsilon = nft.clone();
        without_epsilon.remove_epsilon(Symbol::EPSILON);
        assert_relation(&without_epsilon, |t| m.accepts(t), "remove_epsilon");
        // Reading the transitions backwards also turns the order of the tapes.
        assert_relation(&nft.reverted().inverted(), |t| {
            let reversed = t.iter().map(|w| w.iter().rev().copied().collect()).collect::<Vec<_>>();
            m.accepts(&reversed)
        }, "reverted and inverted");
    }
}
