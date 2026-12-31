# mata-sat-minimization

The smallest automaton for the language of another one, for the automata library Mata. An installed SAT or QBF solver such as CaDiCaL finds it.

```rust,no_run
use mata_core::Nfa;
use mata_sat_minimization::{ExternalSolver, Goal, minimize};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The words a and b, with four states where two are enough.
    let nfa = Nfa::from_word(b"a") | &Nfa::from_word(b"b");

    let goal = Goal::NfaBySat;
    let solver = ExternalSolver::from_environment(goal.logic(), None)?;
    let smallest = minimize(&nfa, goal, |formula| Ok(solver.solve(formula)?))?;

    assert_eq!(smallest.num_states(), 2);
    assert!(smallest.accepts(b"a"));

    Ok(())
}
```

`find_smaller` is the search behind it, for languages that are not given by an automaton.

The automata are those of [`mata-core`](../mata-core). The feature `state64` numbers states with 64 bits instead of 32.
