//! What the property tests of automata and of transducers share.

use mata::{State, Symbol};
use proptest::test_runner::{Config, FileFailurePersistence};

pub(crate) const NUM_SYMBOLS: u32 = 2;

/// `default_cases` cases, or `PROPTEST_CASES` when set.
pub(crate) fn config(default_cases: u32) -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(default_cases);

    Config {
        // Next to the test, as `<file>.proptest-regressions` (the default looks for `src/lib.rs`).
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))),
        ..Config::with_cases(cases)
    }
}

/// The state with index `index` of a model.
pub(crate) fn state(index: usize) -> State {
    State::new(index).unwrap()
}

pub(crate) fn sigma() -> Vec<Symbol> {
    (0..NUM_SYMBOLS).map(Symbol::new).collect()
}

/// Every word over `0..NUM_SYMBOLS` of length at most `max_len`, the shorter ones first.
pub(crate) fn words(max_len: usize) -> Vec<Vec<u32>> {
    let mut words = vec![vec![]];
    let mut layer = vec![vec![]];

    for _ in 0..max_len {
        layer = layer
            .iter()
            .flat_map(|word: &Vec<u32>| {
                (0..NUM_SYMBOLS).map(move |letter| {
                    let mut longer = word.clone();
                    longer.push(letter);

                    longer
                })
            })
            .collect();

        words.extend(layer.iter().cloned());
    }

    words
}
