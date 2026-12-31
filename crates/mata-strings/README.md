# mata-strings

Operations on words by automata and transducers, for the automata library Mata. Transducers replace the matches of a pattern in one word or in all words of a language. Noodles split an equation between words into simpler ones, for solvers of constraints over strings.

```rust
use mata_core::nft::Chain;
use mata_strings::replace::{ReplaceMode, Replacer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = Replacer::new(b"ab", ReplaceMode::All).replace(b"ab", b"")?;

    // Without its ab, the word aabb is ab.
    let output = Chain::new([&filter])?.apply(b"aabb")?;
    assert!(output.accepts(b"ab"));

    Ok(())
}
```

The automata and transducers are those of [`mata-core`](../mata-core). The feature `state64` numbers states with 64 bits instead of 32.
