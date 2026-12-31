//! The interface through which the C++ library Mata calls `mata-core` and the crates around it.
//!
//! # The way of a call
//!
//! 1. A function of the C++ API, declared in `bindings/cpp/include/mata` and defined in `bindings/cpp/src`, checks its
//!    options and takes care of the alphabets, which only C++ code has.
//! 2. It calls a function of the namespace `ffi`, which a header in `bindings/cpp/src/ffi/bridge` declares.
//! 3. The module of this crate with the name of that header has the function, below its bridge.
//! 4. That function calls a method of `mata-core` or of a crate around it, where the algorithm is.
//! 5. The result goes into an object that the C++ caller has made, and the function returns a [`Status`].
//! 6. The C++ function `check` throws the exception that the status stands for, if there is one.
//!
//! # Changing a function
//!
//! A bridge is a module `ffi`, from which the crate `cxx` makes the declarations for both languages. Its C++ code is
//! committed, so that a build of libmata needs no tool for it. After a change of a bridge or of the version of `cxx`,
//! this command writes the files in `bindings/cpp/src/ffi/bridge` anew.
//!
//! ```sh
//! WRITE_BRIDGES=1 cargo test -p mata-cpp --test bridges
//! ```
//!
//! Without the variable, the test fails if a file does not fit its bridge. A build of libmata can succeed with such a
//! file and pass wrong arguments, since the names of the functions do not contain their parameters.
//!
//! Many functions come in pairs, one for automata over symbols and one for automata over intervals. Both have the same
//! name in C++, by `cxx_name`. If one generic function does the work of both, the module imports it a second time under
//! the name of the other one.
//!
//! # Who owns what
//!
//! Relations, posts, targets, sets of states and levels are Rust objects inside of C++ objects. C++ code moves them as
//! bytes and reads their lists in place. Everything else is a call, also the start, a copy and the end of an object.
//! The module `delta` has these calls, and `bindings/cpp/src/ffi/owned.cc` checks the sizes. Alphabets and attributes
//! belong to C++ code alone.
//!
//! The lists in a signature are borrowed and live only until the call returns. The module `bridge` has their types.
//!
//! # Errors
//!
//! The body of a function that can fail runs inside of `report` or `try_report`. They turn an error or a panic into a
//! [`Status`] and keep the message for the thread. A panic becomes the C++ exception `logic_error`. A panic that leaves
//! a function without them ends the program, and so does a lack of memory in Rust code.
//!
//! # Callbacks
//!
//! No exception may pass through Rust code. The class `Visitor` in `bindings/cpp/src/ffi/check.hh` keeps the first one
//! that a callback throws, and from then on it returns the value that ends the work. Its function `check` throws the
//! exception after the call. The class `Guard` there does the same for the other C++ code that Rust code calls, such as
//! streams.
//!
//! # The width of a state
//!
//! A state has 32 bits, or 64 bits with the feature `state64`. The build of libmata sets the feature for
//! `MATA_STATE_BITS=64`. A change needs the tests in both widths.
//!
//! # Other Rust code in the program
//!
//! A program may link libmata together with Rust code of its own. Except with Emscripten and MSVC, the build of libmata
//! hides every name but those of the bridges, so that the two copies of the standard library do not clash. The bridges
//! use no strings, lists or slices of `cxx`, since these need functions of `cxx` with fixed names.

mod automaton;
mod bridge;
mod compose;
mod delta;
mod determinize;
mod formulas;
mod inclusion;
mod intervals;
mod nft;
mod noodles;
mod ops;
mod parser;
mod printing;
mod product;
mod reduce;
mod regex;
mod replace;
mod run;
mod status;
mod trees;
mod words;

pub use intervals::*;
pub use status::Status;

/// The states of the C++ library, as wide as its build says.
pub type State = mata_types::State;

/// The C++ class `mata::AutomatonBase` over `mata::Delta`.
pub type Automaton = mata_core::Nfa;
/// The C++ class `mata::nft::Nft` without its last member, the alphabets, which these functions leave alone.
pub type Nft = mata_core::Nft;
/// The C++ class `mata::Delta`.
pub type Delta = mata_core::Delta;
/// The C++ class `mata::StatePost`.
pub type StatePost = mata_core::delta::Post;
/// The C++ class `mata::SymbolPost`.
pub type SymbolPost = mata_core::delta::Entry;
/// The C++ class `mata::SmallStateSet`.
pub type Targets = mata_core::delta::Targets;
/// The C++ class `mata::utils::SparseSet` of states.
pub type States = mata_types::SparseSet;
/// The C++ class `mata::Transition`.
pub type Transition = mata_core::Transition;
