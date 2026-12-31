//! States, symbols and intervals in the serialized form.
#![cfg(feature = "serde")]

use mata_types::{Interval, IntervalError, State, Symbol};

#[test]
fn numbers() -> Result<(), serde_json::Error> {
    let states = [0, 7].map(State::from);
    assert_eq!(serde_json::to_string(&states)?, "[0,7]");
    assert_eq!(serde_json::from_str::<Vec<State>>("[0,7]")?, states);

    let symbols = [Symbol::from(b'a'), Symbol::EPSILON];
    assert_eq!(serde_json::to_string(&symbols)?, "[97,4294967295]");
    assert_eq!(
        serde_json::from_str::<Vec<Symbol>>("[97,4294967295]")?,
        symbols
    );

    let expected = State::new(State::MAX_STATES).unwrap_err();
    let too_large = State::MAX_STATES.to_string();
    let error = serde_json::from_str::<State>(&too_large).unwrap_err();
    assert!(error.to_string().starts_with(&expected.to_string()));

    Ok(())
}

#[test]
fn intervals() -> Result<(), Box<dyn std::error::Error>> {
    let letters = Interval::new(b'a', b'z')?;
    let json = r#"{"start":97,"end":122}"#;
    assert_eq!(serde_json::to_string(&letters)?, json);
    assert_eq!(serde_json::from_str::<Interval>(json)?, letters);

    for (json, expected) in [
        (r#"{"start":2,"end":1}"#, IntervalError::Empty),
        (
            r#"{"start":2,"end":4294967295}"#,
            IntervalError::JoinsEpsilon,
        ),
    ] {
        let error = serde_json::from_str::<Interval>(json).unwrap_err();
        assert!(error.to_string().starts_with(&expected.to_string()));
    }

    Ok(())
}
