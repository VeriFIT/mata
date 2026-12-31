//! Unrelated automata on several threads, and one automaton shared by several threads.
//!
//! Rust's standard library for Emscripten cannot spawn threads, so these tests do not run there.
#![cfg(not(target_os = "emscripten"))]

use std::error::Error;
use std::sync::Barrier;
use std::thread;

use mata::nft::TapeWords;
use mata::{Alphabet, IntervalNfa, IntervalNft, Level, Nfa, Nft, State, Symbol, regex};

const THREADS: usize = 8;

/// Runs `work` with the number of the thread on many threads that start together.
fn on_many_threads(work: impl Fn(usize) + Sync) {
    let start = Barrier::new(THREADS);

    thread::scope(|scope| {
        for number in 0..THREADS {
            let work = &work;
            let start = &start;

            scope.spawn(move || {
                start.wait();
                work(number);
            });
        }
    });
}

#[test]
fn independent_automata() {
    on_many_threads(|number| {
        let k = 2 + number % 4;
        let pattern = format!("(a|b)*a(a|b){{{k}}}");

        for _ in 0..30 {
            let nfa = regex::parse(&pattern).unwrap();
            let minimal = nfa.determinize().minimize();
            assert_eq!(minimal.num_states(), 1 << (k + 1));
            assert!(nfa.is_equivalent_to(&minimal));

            let complement = minimal.complement(b"ab".map(Symbol::from));
            assert!(complement.is_disjoint_from(&nfa));
        }
    });
}

#[test]
fn one_automaton() -> Result<(), Box<dyn Error>> {
    let nfa = regex::parse("(a|b)*a(a|b){4}")?;
    let num_states = nfa.determinize().num_states();
    let start = nfa.initial[0];
    let successors = nfa.delta[start].targets(b'a').to_vec();

    on_many_threads(|_| {
        for _ in 0..300 {
            assert!(nfa.accepts(b"bbaabab"));
            assert_eq!(nfa.delta[start].targets(b'a'), successors);
        }

        assert_eq!(nfa.determinize().num_states(), num_states);
    });

    Ok(())
}

/// Replaces every a by b and keeps b.
fn a_to_b() -> Nft {
    let [a, b] = b"ab".map(Symbol::from);
    let state = State::from(0);
    let mut nft = Nft::empty_word(2).unwrap();
    nft.insert_transition(state, [a, b], state).unwrap();
    nft.insert_transition(state, [b, b], state).unwrap();

    nft
}

#[test]
fn transducers() {
    let shared = a_to_b();

    on_many_threads(|_| {
        for _ in 0..30 {
            let own = a_to_b();
            let composed = own.compose(&shared).unwrap();
            let words = [b"aba", b"bbb"].map(|word| word.map(Symbol::from));
            let tapes = TapeWords::new()
                .with_word(Level::ZERO, &words[0])
                .with_word(1, &words[1]);

            assert!(composed.accepts_with(&tapes));

            let common = own.intersection(&shared).unwrap().automaton;
            assert_eq!(common.is_equivalent_to(&own), Ok(true));
        }
    });
}

#[test]
fn types() {
    fn is_shared_and_sent<T: Send + Sync>() {}

    is_shared_and_sent::<Nfa>();
    is_shared_and_sent::<IntervalNfa>();
    is_shared_and_sent::<Nft>();
    is_shared_and_sent::<IntervalNft>();
    is_shared_and_sent::<Alphabet>();
    is_shared_and_sent::<regex::RegexProgram>();
    is_shared_and_sent::<mata::strings::replace::Replacer>();
    is_shared_and_sent::<mata::tree::Ta>();
}
