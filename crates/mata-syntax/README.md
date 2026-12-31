# mata-syntax

The `.mata` format of the automata library Mata, for automata of any type. The crate reads the states, symbols and transitions of a text as numbers, and an automata library of your own can keep them as it likes.

```rust
use mata_types::Alphabet;
use mata_syntax::parser::{AutomatonKind, ExplicitReader, ParseError};

fn main() -> Result<(), ParseError> {
    let text = "@NFA\n%Initial idle\n%Final idle\nidle open busy\nbusy close idle\n";
    let mut alphabet = Alphabet::new();
    let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, &mut alphabet);

    // The states idle and busy are q0 and q1, and the symbols open and close are 0 and 1.
    let lines = reader.by_ref().map(|(source, symbol, target)| format!("{source} {symbol} {target}"));
    assert_eq!(lines.collect::<Vec<_>>(), ["q0 0 q1", "q1 1 q0"]);

    let automaton = reader.finish()?.expect("the text is a plain list of transitions");
    assert_eq!(automaton.names.num_states(), 2);

    Ok(())
}
```

It also reads symbols that are formulas over bits. The crate [`mata-core`](../mata-core) turns them into plain symbols, and has the automata of Mata with their operations. The feature `state64` numbers states with 64 bits instead of 32.
