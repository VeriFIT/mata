# mata-simulation

Forward simulations of labelled transition systems. A state simulates another one if it can do all that the other one can, step by step. The crate finds all such pairs of states. Those that simulate each other can be merged.

```rust
use mata_types::State;
use mata_simulation::{Lts, Relation};

let lts = Lts::new(4, [(0, 'a', 2), (1, 'a', 2), (1, 'b', 2), (3, 'a', 2)]);

// The state 2 is final, and only a final state may simulate it.
let simulation = lts.simulation(|state| state == State::from(2));

// The state 1 has the transition of the state 0 and one more.
assert!(simulation.get(0, 1));
assert!(!simulation.get(1, 0));

// The states 0 and 3 simulate each other, so they can be merged into the smaller one.
assert_eq!(simulation.symmetric_quotient_projection(), [0, 1, 2, 0]);
```

It is a part of the automata library Mata, but needs no automaton. The simulations of automata, and the reductions that merge their states, are in [`mata-core`](../mata-core). The feature `state64` numbers states with 64 bits instead of 32.
