# mata-core

Finite automata and transducers, with the operations that verification and string solving need. This is the library Mata in Rust.

```rust
use mata_core::Nfa;

// A program opens files, reads them and closes them. A file may be read many times before it is closed.
let allowed = Nfa {
    delta: [(0, b'o', 1), (1, b'r', 1), (1, b'c', 0)].into(),
    initial: [0].into(),
    finals: [0].into(),
};

// The program can open the next file without closing the last one.
let program = Nfa {
    delta: [(0, b'o', 1), (1, b'r', 2), (2, b'c', 0), (2, b'o', 1)].into(),
    initial: [0].into(),
    finals: [0].into(),
};

// A run in the wrong order, here ororc.
let run = program.find_word_not_in(&allowed).expect("there is one");
assert!(program.accepts(&run) && !allowed.accepts(&run));
```

Regular expressions, tree automata and more are in [other crates](../README.md#crates), and the crate [`mata`](../mata) has all of them.

`cargo doc -p mata-core --no-deps --open` opens the documentation. The option `--document-private-items` adds the algorithms.

## Building and testing

It needs Rust 1.98 or newer. In the repository:

```sh
cargo build -p mata-core
cargo test -p mata-core                 # with 32-bit states
cargo test -p mata-core --all-features  # with 64-bit states
```

## The C++ library

The C++ interface of Mata is in [`bindings/cpp/include/mata`](../../bindings/cpp/include/mata), and the crate [`mata-cpp`](../../bindings/cpp/mata-cpp) connects it with this one.
