//! Property tests that check every operation against a direct simulation of a small random automaton, on all words
//! of length at most `MAX_LEN` over the alphabet `0..NUM_SYMBOLS`.

mod common;

use std::collections::BTreeSet;

use mata::alphabet::Numbers;
use mata::nfa::{
    ComplementOptions, Complementation, Determinization, Direction, Distinction, DotOptions,
    Epsilon, InclusionAlgorithm, InclusionOptions, Minimization, MinimizationOptions, NfaReader,
    ResidualConstruction, ResidualOptions, SubsetConstruction,
};
use mata::{Alphabet, LimitExceeded, Limits, Nfa, Symbol, Transition, Word};
use proptest::prelude::*;

use common::{NUM_SYMBOLS, config, sigma, state, words};

const MAX_STATES: usize = 5;
const MAX_LEN: usize = 5;

/// A small automaton in plain Rust, with which the results of Mata are compared.
#[derive(Clone, Debug)]
struct Model {
    num_states: usize,
    /// `(source, symbol, target)`, where `None` is epsilon.
    transitions: Vec<(usize, Option<u32>, usize)>,
    initial: Vec<usize>,
    accepting: Vec<usize>,
}

impl Model {
    fn epsilon_closure(&self, states: &mut BTreeSet<usize>) {
        let mut stack = states.iter().copied().collect::<Vec<_>>();

        while let Some(state) = stack.pop() {
            for &(source, symbol, target) in &self.transitions {
                if source == state && symbol.is_none() && states.insert(target) {
                    stack.push(target);
                }
            }
        }
    }

    fn accepts(&self, word: &[u32]) -> bool {
        let mut current = self.initial.iter().copied().collect::<BTreeSet<_>>();
        self.epsilon_closure(&mut current);

        for &letter in word {
            let mut next = self
                .transitions
                .iter()
                .filter(|&&(source, symbol, _)| current.contains(&source) && symbol == Some(letter))
                .map(|&(_, _, target)| target)
                .collect::<BTreeSet<_>>();

            self.epsilon_closure(&mut next);
            current = next;
        }

        self.accepting.iter().any(|state| current.contains(state))
    }

    fn to_nfa(&self) -> Nfa {
        let mut nfa = Nfa::with_states(self.num_states);
        nfa.initial = self.initial.iter().copied().map(state).collect();
        nfa.finals = self.accepting.iter().copied().map(state).collect();
        nfa.delta.extend(self.transitions());

        nfa
    }

    fn transitions(&self) -> impl Iterator<Item = Transition> {
        self.transitions.iter().map(|&(source, symbol, target)| {
            let symbol = symbol.map_or(Symbol::EPSILON, Symbol::new);
            Transition::new(state(source), symbol, state(target))
        })
    }
}

fn model(with_epsilon: bool) -> impl Strategy<Value = Model> {
    (1..=MAX_STATES).prop_flat_map(move |n| {
        let symbol = if with_epsilon {
            prop_oneof![4 => (0..NUM_SYMBOLS).prop_map(Some), 1 => Just(None)].boxed()
        } else {
            (0..NUM_SYMBOLS).prop_map(Some).boxed()
        };

        let states = (0..n).collect::<Vec<_>>();

        (
            Just(n),
            proptest::collection::vec((0..n, symbol, 0..n), 0..=3 * n),
            proptest::sample::subsequence(states.clone(), 0..=n),
            proptest::sample::subsequence(states, 0..=n),
        )
            .prop_map(|(num_states, transitions, initial, accepting)| Model {
                num_states,
                transitions,
                initial,
                accepting,
            })
    })
}

fn word(raw: &[u32]) -> Word {
    raw.iter().copied().map(Symbol::new).collect()
}

fn raw(word: &[Symbol]) -> Vec<u32> {
    word.iter().map(|symbol| symbol.value()).collect()
}

/// Asserts that `nfa` accepts exactly the words (up to `MAX_LEN`) for which `expected` holds.
fn assert_language(nfa: &Nfa, expected: impl Fn(&[u32]) -> bool, what: &str) {
    for w in words(MAX_LEN) {
        assert_eq!(
            nfa.accepts(word(&w)),
            expected(&w),
            "{what} on {w:?}\n{nfa:?}"
        );
    }
}

proptest! {
    #![proptest_config(config(256))]

    #[test]
    fn construction_and_membership(m in model(true)) {
        let nfa = m.to_nfa();
        prop_assert_eq!(nfa.num_states(), m.num_states);
        assert_language(&nfa, |w| m.accepts(w), "membership");

        let listed = nfa.delta.transitions().collect::<Vec<_>>();
        prop_assert!(listed.is_sorted_by(|a, b| a < b), "transitions are sorted");
        prop_assert_eq!(nfa.delta.num_transitions(), listed.len());
        prop_assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), m.transitions().collect());

        for t in m.transitions() {
            prop_assert!(nfa.delta.contains(t.source, t.symbol, t.target));
            prop_assert!(nfa.delta[t.source].targets(t.symbol).contains(&t.target));
        }
    }

    #[test]
    fn union_intersection_concat(a in model(true), b in model(true)) {
        let x = a.to_nfa();
        let y = b.to_nfa();
        assert_language(&x.union(&y), |w| a.accepts(w) || b.accepts(w), "union");
        assert_language(&(&x | &y), |w| a.accepts(w) || b.accepts(w), "|");
        assert_language(&x.intersection(&y).automaton, |w| a.accepts(w) && b.accepts(w), "intersection");
        assert_language(&(&x & &y), |w| a.accepts(w) && b.accepts(w), "&");
        assert_language(
            &x.concat(&y),
            |w| (0..=w.len()).any(|i| a.accepts(&w[..i]) && b.accepts(&w[i..])),
            "concat",
        );
        let mut z = x.clone();
        z |= &y;
        assert_language(&z, |w| a.accepts(w) || b.accepts(w), "|=");
    }

    #[test]
    fn difference_and_complement(a in model(true), b in model(true)) {
        let x = a.to_nfa();
        let y = b.to_nfa();
        assert_language(&x.difference(&y), |w| a.accepts(w) && !b.accepts(w), "difference");

        for algorithm in [Complementation::Classical, Complementation::Brzozowski] {
            let options = ComplementOptions { algorithm, ..Default::default() };
            let complement = x.complement_with(sigma(), options);
            prop_assert!(complement.is_deterministic());
            prop_assert_eq!(complement.is_complete(sigma()), Ok(true));
            assert_language(&complement, |w| !a.accepts(w), "complement");
        }

        prop_assert!(x.complement(sigma()).complement(sigma()).is_equivalent_to(&x));
    }

    #[test]
    fn determinize_minimize_reduce(m in model(true)) {
        let nfa = m.to_nfa();
        let dfa = nfa.determinize();
        prop_assert!(dfa.is_deterministic());
        assert_language(&dfa, |w| m.accepts(w), "determinize");

        for construction in [SubsetConstruction::Classical, SubsetConstruction::default()] {
            let other = nfa.determinize_with(Determinization { construction, ..Default::default() });
            prop_assert!(other.is_deterministic());
            prop_assert_eq!(other.num_states(), dfa.num_states());
            prop_assert_eq!(other.delta.num_transitions(), dfa.delta.num_transitions());
            assert_language(&other, |w| m.accepts(w), "determinize_with");
        }

        let [hopcroft, brzozowski] = [Minimization::Hopcroft, Minimization::Brzozowski]
            .map(|algorithm| nfa.minimize_with(MinimizationOptions { algorithm, ..Default::default() }));

        for minimal in [&brzozowski, &hopcroft] {
            prop_assert!(minimal.is_deterministic());
            prop_assert!(minimal.is_minimal());
            assert_language(minimal, |w| m.accepts(w), "minimize");
            prop_assert_eq!(minimal.minimize().num_states(), minimal.num_states());
        }

        if dfa.num_states() > hopcroft.num_states() {
            prop_assert!(!dfa.is_minimal());
        }

        prop_assert_eq!(brzozowski.num_states(), hopcroft.num_states());

        let mut trimmed = dfa.clone();
        trimmed.trim();

        // Trimming leaves no state for the empty language, and the minimal DFA has one.
        if trimmed.num_states() > 0 {
            let (direct, _) = trimmed.minimize_dfa()?;
            assert_language(&direct, |w| m.accepts(w), "minimize_dfa");
            prop_assert_eq!(direct.num_states(), hopcroft.num_states());
        }

        for direction in [Direction::Forward, Direction::Backward] {
            let (reduced, _) = nfa.reduce_by_simulation(direction);
            assert_language(&reduced, |w| m.accepts(w), "reduce_by_simulation");
            prop_assert!(reduced.num_states() <= nfa.num_states());

            for construction in [ResidualConstruction::After, ResidualConstruction::During] {
                let options = ResidualOptions { direction, construction, ..Default::default() };
                let residual = nfa.residual_automaton_with(options);
                assert_language(&residual, |w| m.accepts(w), "residual_automaton");
            }
        }
    }

    #[test]
    fn limits(a in model(true), b in model(true)) {
        let x = a.to_nfa();
        let y = b.to_nfa();
        let at = |max_states| Limits::new().max_states(max_states);
        let exceeded = |max_states| Some(LimitExceeded::States { max_states });

        // Without a limit, the bounded operations build what the plain ones build. The DFA and the difference fit
        // exactly their own size.
        let dfa = x.determinize();
        prop_assert!(x.determinize_within(&Limits::new())?.is_identical(&dfa));
        prop_assert!(x.determinize_within(&at(dfa.num_states()))?.is_identical(&dfa));

        if let Some(too_few) = dfa.num_states().checked_sub(1) {
            prop_assert_eq!(x.determinize_within(&at(too_few)).err(), exceeded(too_few));
        }

        let difference = x.difference(&y);
        prop_assert!(x.difference_within(&y, &Limits::new())?.is_identical(&difference));
        prop_assert!(x.difference_within(&y, &at(difference.num_states()))?.is_identical(&difference));

        if let Some(too_few) = difference.num_states().checked_sub(1) {
            prop_assert_eq!(x.difference_within(&y, &at(too_few)).err(), exceeded(too_few));
        }

        // The automaton is determinized at most once. A minimal DFA is unique only up to the numbers of its states.
        let minimal = x.minimize();
        let enough = at(dfa.num_states().max(minimal.num_states()));

        for limits in [Limits::new(), enough] {
            let within = x.minimize_within(&limits)?;
            prop_assert!(within.is_equivalent_to(&minimal));
            prop_assert_eq!(within.num_states(), minimal.num_states());
        }

        if let Some(too_few) = minimal.num_states().checked_sub(1) {
            prop_assert_eq!(x.minimize_within(&at(too_few)).err(), exceeded(too_few));
        }

        let complement = x.complement(sigma());
        prop_assert!(x.complement_within(sigma(), &Limits::new())?.is_identical(&complement));
        let too_few = complement.num_states() - 1;
        prop_assert_eq!(x.complement_within(sigma(), &at(too_few)).err(), exceeded(too_few));
        let enough = at(dfa.num_states().max(complement.num_states()));
        prop_assert!(x.complement_within(sigma(), &enough)?.is_identical(&complement));
    }

    #[test]
    fn reverse_trim_remove_epsilon(m in model(true)) {
        let nfa = m.to_nfa();
        assert_language(&nfa.reverted(), |w| m.accepts(&w.iter().rev().copied().collect::<Vec<_>>()), "reverse");
        prop_assert!(nfa.reverted().reverted().is_equivalent_to(&nfa));

        let mut trimmed = nfa.clone();
        trimmed.trim();
        assert_language(&trimmed, |w| m.accepts(w), "trim");
        prop_assert_eq!(trimmed.useful_states().len(), trimmed.num_states());

        let mut without_epsilon = nfa.clone();
        without_epsilon.remove_epsilon(Symbol::EPSILON);
        prop_assert!(without_epsilon.delta.transitions().all(|t| t.symbol != Symbol::EPSILON));
        assert_language(&without_epsilon, |w| m.accepts(w), "remove_epsilon");

        let mut complete = nfa.clone();
        let before = complete.num_states();
        let sink = complete.make_complete(sigma(), None);
        prop_assert_eq!(sink.is_some(), complete.num_states() == before + 1);
        assert_language(&complete, |w| m.accepts(w), "make_complete");
        complete.remove_epsilon(Symbol::EPSILON);
        prop_assert_eq!(complete.is_complete(sigma()), Ok(true));
    }

    #[test]
    fn emptiness_and_witnesses(m in model(true)) {
        let nfa = m.to_nfa();
        let accepted = words(MAX_LEN).into_iter().find(|w| m.accepts(w));
        prop_assert_eq!(nfa.is_lang_empty(), nfa.find_accepted_word().is_none());
        if accepted.is_some() {
            prop_assert!(!nfa.is_lang_empty());
        }

        if let Some(w) = nfa.find_accepted_word() {
            prop_assert!(m.accepts(&raw(&w)));
        }

        if let Some(w) = nfa.find_shortest_word() {
            prop_assert!(m.accepts(&raw(&w)));
            if let Some(shortest) = &accepted {
                prop_assert_eq!(w.len(), shortest.len());
            }
        }

        if let Some(run) = nfa.find_accepting_run() {
            prop_assert_eq!(run.path.len(), run.word.len() + 1);
            prop_assert!(nfa.initial.contains(run.path[0]));
            prop_assert!(nfa.finals.contains(*run.path.last().unwrap()));

            for (&[source, target], &symbol) in run.path.array_windows().zip(&run.word) {
                prop_assert!(nfa.delta.contains(source, symbol, target));
            }
        }

        let mut listed = nfa.words_up_to(3).collect::<Vec<_>>();
        listed.sort();

        let mut expected =
            words(3).into_iter().filter(|w| m.accepts(w)).map(|w| word(&w)).collect::<Vec<_>>();

        expected.sort();
        prop_assert_eq!(listed, expected);
    }

    #[test]
    fn universality(m in model(true)) {
        let nfa = m.to_nfa();
        match nfa.find_rejected_word(sigma()) {
            Some(w) => prop_assert!(!nfa.is_universal(sigma()) && !m.accepts(&raw(&w))),
            None => prop_assert!(nfa.is_universal(sigma()) && words(MAX_LEN).iter().all(|w| m.accepts(w))),
        }

        prop_assert_eq!(nfa.is_universal(sigma()), nfa.complement(sigma()).is_lang_empty());
    }

    #[test]
    fn inclusion_and_equivalence(a in model(true), b in model(true)) {
        let x = a.to_nfa();
        let y = b.to_nfa();
        let includes = words(MAX_LEN).iter().all(|w| !a.accepts(w) || b.accepts(w));

        for algorithm in [InclusionAlgorithm::Antichains, InclusionAlgorithm::Congruence] {
            let options = InclusionOptions { algorithm, ..Default::default() };
            let witness = x.find_word_not_in_with(&y, options);
            prop_assert_eq!(x.is_included_in_with(&y, options), witness.is_none());
            prop_assert_eq!(
                x.is_equivalent_to_with(&y, options),
                x.find_distinguishing_word_with(&y, options).is_none()
            );

            match witness {
                Some(w) => prop_assert!(a.accepts(&raw(&w)) && !b.accepts(&raw(&w)), "witness {w:?}"),
                None => prop_assert!(includes),
            }
        }

        prop_assert!(x.is_included_in(&x.union(&y)));
        prop_assert!(x.intersection(&y).automaton.is_included_in(&x));

        match x.find_common_word(&y) {
            Some(w) => prop_assert!(a.accepts(&raw(&w)) && b.accepts(&raw(&w)), "common word {w:?}"),
            None => prop_assert!(words(MAX_LEN).iter().all(|w| !a.accepts(w) || !b.accepts(w))),
        }

        prop_assert_eq!(x.is_disjoint_from(&y), x.find_common_word(&y).is_none());
        prop_assert_eq!(x.is_disjoint_from(&y), x.intersection(&y).automaton.is_lang_empty());

        match x.find_distinguishing_word(&y) {
            Some(Distinction::OnlyFirst(w)) => prop_assert!(a.accepts(&raw(&w)) && !b.accepts(&raw(&w))),
            Some(Distinction::OnlySecond(w)) => prop_assert!(!a.accepts(&raw(&w)) && b.accepts(&raw(&w))),
            None => prop_assert!(words(MAX_LEN).iter().all(|w| a.accepts(w) == b.accepts(w))),
        }

        prop_assert!(x.is_equivalent_to(&x.determinize()));
        prop_assert!(x.is_equivalent_to(&x.reduce_by_simulation(Direction::Forward).0));
    }

    #[test]
    fn text_round_trip(m in model(true)) {
        let nfa = m.to_nfa();
        let parsed = nfa.to_string().parse::<Nfa>()?;
        prop_assert!(parsed.is_equivalent_to(&nfa), "{}", nfa);

        let mut names = Alphabet::new();
        for name in ["zero", "one"] {
            names.insert_name(name)?;
        }

        let mut text = String::new();
        nfa.write_mata(&names, &mut text)?;
        prop_assert!(!text.contains(" 0 ") && !text.contains(" 1 "));
        let reparsed = NfaReader::new().read(&text, &mut names)?.automaton;
        prop_assert_eq!(names.len(), 2, "no new names");
        prop_assert!(reparsed.is_equivalent_to(&nfa), "{}", text);

        let mut dot = String::new();
        nfa.write_dot(&Numbers, DotOptions::default(), &mut dot)?;
        prop_assert!(dot.starts_with("digraph"));
    }

    #[test]
    fn epsilon_as_a_letter(m in model(true)) {
        let nfa = m.to_nfa();
        let options = Determinization { epsilon: Epsilon::Symbol, ..Default::default() };
        let dfa = nfa.determinize_with(options);
        prop_assert!(dfa.is_deterministic());

        // The runs are read as they are, so the word of a run is accepted with its epsilons.
        let run = nfa.find_accepting_run();
        prop_assert_eq!(run.is_none(), nfa.is_lang_empty());

        if let Some(run) = run {
            prop_assert!(dfa.accepts_with(&run.word, Epsilon::Symbol));
        }
    }

    #[test]
    fn clone(m in model(false)) {
        let nfa = m.to_nfa();
        let mut copy = nfa.clone();
        prop_assert!(copy.is_identical(&nfa));
        let extra = copy.add_state();
        copy.initial.insert(extra);
        copy.finals.insert(extra);
        prop_assert_eq!(nfa.num_states(), m.num_states);
        prop_assert!(copy.accepts(b""));
        prop_assert_eq!(nfa.accepts(b""), m.accepts(&[]));
    }
}
