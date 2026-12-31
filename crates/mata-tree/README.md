# mata-tree

Tree automata and tree transducers, for the automata library Mata. These automata read trees such as `f(a, g(a))`.

```rust
use mata_core::State;
use mata_tree::{RankError, Rule, Ta, Tree};

fn main() -> Result<(), RankError> {
    // The trees over the binary f and the leaf a.
    let state = State::from(0);
    let mut automaton = Ta::new();
    automaton.insert(Rule::leaf('a', state))?;
    automaton.insert(Rule::new('f', &[state, state], state))?;
    automaton.insert_final(state);

    assert!(automaton.accepts(&Tree::new('f', [Tree::leaf('a'), Tree::leaf('a')])));
    assert!(!automaton.accepts(&Tree::new('f', [Tree::leaf('a'), Tree::leaf('b')])));

    Ok(())
}
```

Automata over words are in [`mata-core`](../mata-core). The feature `state64` numbers states with 64 bits instead of 32.
