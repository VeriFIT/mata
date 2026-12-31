//! Regular expressions as automata, and automata as regular expressions.

mod program;
mod writer;

use std::collections::BTreeSet;

use mata_core::State;
use mata_regex::{Encoding, RegexOptions, RegexProgram};

fn utf8_options() -> RegexOptions {
    RegexOptions {
        encoding: Encoding::Utf8,
        ..RegexOptions::default()
    }
}

fn epsilon_options(encoding: Encoding) -> RegexOptions {
    RegexOptions {
        encoding,
        keeps_epsilon: true,
        ..RegexOptions::default()
    }
}

/// Whether the automaton of `program` accepts `word`.
fn accepts(program: &RegexProgram, word: &[u8]) -> bool {
    let mut current = closure(program, BTreeSet::from([program.initial()]));

    for byte in word {
        let next = current
            .iter()
            .flat_map(|&source| {
                let from = program.edges().partition_point(|edge| edge.source < source);

                program.edges()[from..]
                    .iter()
                    .take_while(move |edge| edge.source == source)
            })
            .filter(|edge| edge.bytes.contains(byte))
            .map(|edge| edge.target)
            .collect();
        current = closure(program, next);
    }

    program.finals().iter().any(|state| current.contains(state))
}

fn closure(program: &RegexProgram, mut states: BTreeSet<State>) -> BTreeSet<State> {
    let mut open = states.iter().copied().collect::<Vec<_>>();

    while let Some(source) = open.pop() {
        let from = program
            .epsilon_edges()
            .partition_point(|edge| edge.source < source);

        let targets = program.epsilon_edges()[from..]
            .iter()
            .take_while(|edge| edge.source == source)
            .map(|edge| edge.target);

        for target in targets {
            if states.insert(target) {
                open.push(target);
            }
        }
    }

    states
}
