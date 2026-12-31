# mata-types

States, symbols, alphabets and the other basic types that the crates of the automata library Mata share. The operations on automata are in [`mata-core`](../mata-core), which has all these types, too.

```rust
use mata_types::{Alphabet, Symbol};

// Every new name gets the next symbol.
let mut alphabet = Alphabet::new();
assert_eq!(alphabet.insert_name("open"), Ok(Symbol::new(0)));
assert_eq!(alphabet.insert_name("close"), Ok(Symbol::new(1)));
assert_eq!(alphabet.name(0_u32), Some("open"));
```

The feature `serde` serializes states, symbols, intervals and alphabets, and `state64` numbers states with 64 bits instead of 32.
