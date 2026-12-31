# mata-regex

Regular expressions of the automata library Mata. A pattern in the RE2 syntax becomes an automaton over bytes, and the language of an automaton becomes a pattern or a term of SMT-LIB.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let nfa = mata_regex::parse("a(b|bb)*")?;

    assert!(nfa.accepts(b"abb"));
    assert_eq!(mata_regex::to_string(&nfa.minimize())?, "ab*");

    Ok(())
}
```

The automata are those of [`mata-core`](../mata-core). The feature `state64` numbers states with 64 bits instead of 32.
