//! The serialized form of automata.

use mata_core::nfa::RandomShape;
use mata_core::{IntervalNfa, Nfa};

use crate::interval;

#[test]
fn form() -> Result<(), serde_json::Error> {
    let mut nfa = Nfa::with_states(4);
    nfa.delta.extend([(2, 7u32, 0), (0, 5, 2), (0, 5, 1)]);

    nfa.initial = [2, 0].into();
    nfa.finals = [1].into();

    let json = concat!(
        r#"{"num_states":4,"initial":[0,2],"final":[1],"transitions":["#,
        r#"{"source":0,"symbol":5,"target":1},"#,
        r#"{"source":0,"symbol":5,"target":2},"#,
        r#"{"source":2,"symbol":7,"target":0}]}"#,
    );

    assert_eq!(serde_json::to_string(&nfa)?, json);

    let read = serde_json::from_str::<Nfa>(json)?;
    assert!(read.is_identical(&nfa));
    assert_eq!(read.num_states(), 4);

    Ok(())
}

#[test]
fn random_automata() -> Result<(), serde_json::Error> {
    for seed in 0..50 {
        let shape = RandomShape {
            num_states: 20,
            num_symbols: 3,
            num_transitions: 25,
            num_finals: 4,
        };

        let nfa = Nfa::random(shape, seed);
        let read = serde_json::from_str::<Nfa>(&serde_json::to_string(&nfa)?)?;
        assert!(read.is_identical(&nfa));
        assert_eq!(read.num_states(), nfa.num_states());
    }

    Ok(())
}

#[test]
fn intervals() -> Result<(), serde_json::Error> {
    let nfa = IntervalNfa {
        delta: [(0, interval(3, 9), 1), (1, interval(4, 4), 1)].into(),
        initial: [0].into(),
        finals: [1].into(),
    };

    let read = serde_json::from_str::<IntervalNfa>(&serde_json::to_string(&nfa)?)?;
    assert!(read.is_identical(&nfa));

    Ok(())
}

#[test]
fn errors() {
    let message = |json: &str| serde_json::from_str::<Nfa>(json).unwrap_err().to_string();

    for unknown in [
        r#"{"num_states":3,"initial":[3],"final":[],"transitions":[]}"#,
        r#"{"num_states":3,"initial":[0],"final":[3],"transitions":[]}"#,
        r#"{"num_states":3,"initial":[],"final":[],"transitions":[{"source":3,"symbol":0,"target":0}]}"#,
        r#"{"num_states":3,"initial":[],"final":[],"transitions":[{"source":0,"symbol":0,"target":3}]}"#,
    ] {
        assert!(message(unknown).starts_with("state q3 is not below num_states = 3"));
    }

    let huge = format!(
        r#"{{"num_states":{},"initial":[],"final":[],"transitions":[]}}"#,
        usize::MAX
    );
    assert!(serde_json::from_str::<Nfa>(&huge).is_err());
}
