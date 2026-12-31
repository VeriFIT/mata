# Mata in Rust

Mata is a library of finite automata and transducers for verification and string solving. In Rust, it is the crate [`mata`](mata). It needs Rust 1.98 or newer.

```sh
cargo add mata --git https://github.com/VeriFIT/mata
```

```rust
use mata::regex;

let a = regex::parse("(a|b)*abb")?;
let b = regex::parse("(a|b)*b")?;
assert!(a.is_included_in(&b));

// A word of b that is not in a.
let word = b.find_word_not_in(&a).unwrap();
assert!(b.accepts(&word) && !a.accepts(&word));
```

More: [API documentation](https://verifit.github.io/mata/devel/docs/rust/mata/), [examples](mata/examples)

## Crates

| Crate                                            | Contents                                                                     |
| ------------------------------------------------ | ---------------------------------------------------------------------------- |
| [`mata`](mata)                                   | The whole library in one crate                                               |
| [`mata-core`](mata-core)                         | Automata and transducers with their operations, mintermization               |
| [`mata-regex`](mata-regex)                       | Regular expressions as automata and back                                     |
| [`mata-strings`](mata-strings)                   | Replacements in words and languages, noodles and segments of equations       |
| [`mata-tree`](mata-tree)                         | Tree automata and tree transducers                                           |
| [`mata-sat-minimization`](mata-sat-minimization) | The smallest automaton for a language, by a SAT or QBF solver                |
| [`mata-lazy`](mata-lazy)                         | Emptiness of combinations of automata and transducers, without building them |
| [`mata-logic`](mata-logic)                       | Decision procedures for logics by automata                                   |
| [`mata-simulation`](mata-simulation)             | Simulations of labelled transition systems                                   |
| [`mata-syntax`](mata-syntax)                     | The `.mata` format                                                           |
| [`mata-types`](mata-types)                       | States, symbols, alphabets and other basic types                             |
| [`mata-cli`](mata-cli)                           | The [`mata` command](#the-mata-command)                                      |
| [`mata-cpp`](../bindings/cpp/mata-cpp)           | The interface for C++                                                        |

To add an operation, follow the steps in [CONTRIBUTING.md](../CONTRIBUTING.md#the-rust-part).

## Building and testing

```sh
just rust       # builds and tests everything
just rust lint  # checks the formatting and runs Clippy
```

With Cargo alone:

```sh
cargo test --workspace                 # with 32-bit states
cargo test --workspace --all-features  # with 64-bit states
```

[README-WASM.md](../README-WASM.md#building-the-rust-library-to-wasm) has the commands for WebAssembly.

## The `mata` command

It runs [operations on automata](../docs/src/cli.md) and programs in [Mata Script](../docs/src/script-language.md).

```sh
cargo build --release --package mata-cli
target/release/mata --help
```

With Nix, it is the package `mataCli` of the flake.
