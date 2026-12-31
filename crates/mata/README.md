# mata

Finite automata and transducers for verification and string solving. This is the library
[Mata](https://github.com/VeriFIT/mata) in Rust, by the VeriFIT group at FIT BUT.

```rust
use mata::regex;

fn main() -> Result<(), regex::RegexError> {
    let a = regex::parse("(a|b)*abb")?;
    let b = regex::parse("(a|b)*b")?;
    assert!(a.is_included_in(&b));

    // A word that only the second one matches.
    let word = b.find_word_not_in(&a).expect("there is one");
    assert!(b.accepts(&word) && !a.accepts(&word));

    assert_eq!(a.minimize().num_states(), 4);

    Ok(())
}
```

It needs Rust 1.98 or newer.

```toml
[dependencies]
mata = { git = "https://github.com/VeriFIT/mata" }
```

The automata, the transducers and the `.mata` format are at the root of the crate. The rest is in modules.

| Module             | Contents                                                                     |
| ------------------ | ---------------------------------------------------------------------------- |
| `regex`            | Regular expressions as automata and back                                     |
| `strings`          | Replacements in words and languages, noodles of string equations             |
| `tree`             | Tree automata and tree transducers                                           |
| `sat_minimization` | The smallest automaton for a language, by a SAT or QBF solver                |
| `lazy`             | Emptiness of combinations of automata and transducers, without building them |
| `logic`            | Decision procedures for logics by automata                                   |

More: [API documentation](https://verifit.github.io/mata/devel/docs/rust/mata/), [examples](https://github.com/VeriFIT/mata/tree/devel/crates/mata/examples)
