# Mata: The Automata Library {#readme}

[![GitHub tag](https://img.shields.io/github/tag/VeriFIT/mata.svg)](https://github.com/VeriFIT/mata)
[![Quality](https://github.com/VeriFIT/mata/actions/workflows/code-quality.yml/badge.svg)](https://github.com/VeriFIT/mata/actions/workflows/code-quality.yml)
[![Python-Binding (build-&-test)](https://github.com/VeriFIT/mata/actions/workflows/python-binding.yml/badge.svg?branch=master)](https://github.com/VeriFIT/mata/actions/workflows/python-binding.yml)
[![codecov](https://codecov.io/gh/VeriFIT/mata/branch/master/graph/badge.svg?token=9VAVD19N4D)](https://codecov.io/gh/VeriFIT/mata)

Mata is an open source automata library that offers interface for different kinds of automata, e.g. (non-)deterministic finite automata (NFAs), (non-)deterministic finite transducers, etc. Currently, Mata offers three interfaces:

1. An efficient library implemented in C/C++,
2. A flexible wrapper implemented in Python that uses the efficient library, and
3. Rust bindings with a safe API over the efficient library.

The [website of Mata](https://verifit.github.io/mata/) gives an overview of the library, its documentation
([C++](https://verifit.github.io/mata/master/docs/cpp/), [Python](https://verifit.github.io/mata/master/docs/python/),
[Rust](https://verifit.github.io/mata/master/docs/rust/mata/)), and a
[playground](https://verifit.github.io/mata/master/playground/) that runs Mata in the browser. The
[development website](https://verifit.github.io/mata/devel/) tracks the `devel` branch.

## Installation {#installation}

### Nix {#nix}

Available in [nixpkgs](https://github.com/NixOS/nixpkgs/) (maintained by [@Adda0](https://github.com/Adda0)) as `pkgs.mata`:

```shell
nix build nixpkgs#mata
```

This repo also provides a flake (maintained by [@Adda0](https://github.com/Adda0)) with [flake-compat](https://github.com/NixOS/flake-compat) and an overlay:

```shell
nix build github:VeriFIT/mata
```

The flake also packages the Rust bindings with their examples (`mataRust`) and the `mata` command-line interface
(`mataCli`):

```shell
nix build github:VeriFIT/mata#mataRust
nix run github:VeriFIT/mata#mataCli -- --help
```

The packages have these outputs:

| Package      | Outputs                                                                     |
| ------------ | --------------------------------------------------------------------------- |
| `mata`       | `out` (`libmata.a`), `dev` (headers and the CMake package), `doc` (Doxygen) |
| `mataShared` | `out` (`libmata.so`), `dev` (headers and the CMake package)                 |
| `mataPy`     | `out` (the `libmata` module), `dist` (the wheel), `doc` (Sphinx)            |
| `mataRust`   | `out` (the examples), `doc` (rustdoc)                                       |
| `mataCli`    | `out` (the `mata` program and its bash completion), `man` (`man mata`, …)   |

`mata` (also `mataStatic`) is the static library, which C++ executables, the Rust bindings, and `mataCli` link.
`mataShared` is the shared library, which the Python modules load as one copy. `mataRust` and `mataCli` link the
C++ library of the `mata` package instead of building their own.

For development:

```shell
nix develop github:VeriFIT/mata
```

The development shell includes Cargo, rustc, Clippy, and rustfmt from a lockfile-pinned stable Rust toolchain.
The Python environment of the development shell is built from `uv.lock`, the same versions `uv sync` installs, with the
bindings installed editable from the checkout. Build their extensions in place with `just bindings python build`.

New build directories use Ninja, and Linux builds link with `mold`. An existing build directory keeps its generator until
you delete it.

C++ builds in the development shell go through `ccache`, whose cache is shared by all Git worktrees and `jj` workspaces
inside the main checkout. To build without it, set `MATA_USE_CCACHE=OFF` for `make` or `just`, or pass
`-DMATA_USE_CCACHE=OFF` to CMake.

At most `COMPILE_SLOTS` compilers started through `ccache` run at once, counted over all builds of the user. The default
is seven eighths of the cores. As parallel builds share the slots, `JOBS` defaults to the same number in the shell. Set
`COMPILE_SLOTS=0` to remove the limit; `JOBS` then stays at seven eighths of the cores. When shells use
different values, the largest one limits the total.
`just heavy <slots> <command>` makes any other command wait for that many free slots, e.g. parallel tests.
Compilers also stay off the CPUs that measurements have claimed with `scripts/cpu_slots.py` of
[automata-lib-bench](https://github.com/VeriFIT/automata-lib-bench) (Linux only), and wait when all are claimed.

### Download pre-built binaries from GitHub {#download-pre-built-binaries-from-github}

You can download pre-built binaries from the [releases](https://github.com/VeriFIT/mata/releases) page on GitHub.

### Building and installing from sources {#building-and-installing-from-sources}

For a successful installation of Mata, `cmake` of version `3.23.0` (or higher) and a C++ compiler with a support of C++-20 standard is required.
From optional requirements, `doxygen` is required for a generation of the documentation and `catch2` is required for the unit testing (Mata can still be compiled without these optional dependencies).

The Mata library further depends on the following libraries, included in the `./3rdparty/` directory:

- `re2` for regular expression parsing and the corresponding automata construction, and
- `simlib` for a simulation computation.

The experimental reduction of automata to automata with the minimum number of states (`reduce()` with the `"sat"` or `"qbf"` algorithm) runs an external SAT or QBF solver.
Mata finds the solver in `PATH` (CaDiCaL, Kissat, CryptoMiniSat, or PicoSAT; DepQBF or CAQE), or uses the command in the environment variable `MATA_SAT_SOLVER` or `MATA_QBF_SOLVER`.
For example, run `apt install cadical depqbf` or `brew install cadical depqbf`.
The solvers are needed only for this reduction, not for building or using the rest of Mata.

To build the library, run the following:

```shell
git clone https://github.com/VeriFIT/mata
cd mata
make release
```

Mata links **[mimalloc](https://github.com/microsoft/mimalloc)** as the memory allocator by default. An installed
mimalloc is used when CMake finds one; otherwise CMake fetches it and links it statically. To use the system allocator
instead, build with `MATA_USE_MIMALLOC=OFF`:

```shell
make release MATA_USE_MIMALLOC=OFF
```

A build that cannot fetch (`FETCHCONTENT_FULLY_DISCONNECTED=ON`, as in Nix) needs mimalloc installed or the option
off. The allocator applies to the final executable, so consumers linking `libmata.a` without the exported CMake target
must also link mimalloc themselves. The Rust bindings link it themselves: statically when mimalloc's static library is
installed, shared otherwise.
A measurement over Mata operations on the automata-lib-bench TACAS'24 experiments and selected NFT programs reduced total runtime by 26.6%; the effect varies by workload.

Independently of the global allocator, Mata chooses how it allocates the heap blocks of `Delta` (the transitions of
automata), with `MATA_DELTA_ALLOCATOR`:

- `std` (the default) takes them from the global `operator new`/`delete`, i.e., whatever allocator the executable uses.
- `pool` carves them from thread-local 1 MiB chunks in allocation order, so a `Delta` built state by state lies in
  consecutive memory. It is faster on composition-heavy workloads. The chunks are reused, but never returned to the
  operating system before the process exits.

Select it per process with the environment variable, without rebuilding:

```shell
MATA_DELTA_ALLOCATOR=pool ./my-program
```

The variable is read on the first allocation and fixed for the rest of the process; an unknown value throws
`std::invalid_argument`. The CMake option of the same name sets the default used when the variable is unset:
`make release MATA_DELTA_ALLOCATOR=pool`.

mimalloc, in contrast, replaces the allocator of the whole process, so it is chosen when the executable is linked
(the default, `MATA_USE_MIMALLOC=ON`) or started (`LD_PRELOAD=/path/to/libmimalloc.so ./my-program`), never while it
runs. The two combine freely. When the memory runs out, the system allocator makes Mata throw `std::bad_alloc`, while
mimalloc may abort the process instead.

In order to install the library, you can run

```shell
sudo make install
```

In order to verify the functionality of the library, you can run the test suite:

```shell
make test
```

On Windows, build with CMake directly, using MinGW-w64 GCC (e.g., from MSYS2 UCRT64) or MSVC from Visual Studio 2022
17.14 or newer:

```shell
cmake -B build -S . -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release
ctest --test-dir build --build-config Release
```

Only the static library is supported on Windows. mimalloc is off by default there, and the reduction with external SAT
and QBF solvers is unavailable. The Python binding is not supported on Windows yet.

You might, need to install the dependencies to measure the coverage of the tests.
Run the following to install the dependencies for macOS:

```shell
brew install lcov gcovr
```

Run the following to install the dependencies for Ubuntu:

```shell
sudo apt install -y build-essential lcov gcovr xdg-utils
```

## Python binding {#python-binding}

Mata offers binding of its efficient library to Python. You can install the binding as a Python
package on your system as follows.

### Installation from PyPI {#installation-from-pypi}

To install the latest version from the PyPI repository, run:

```shell
# Using uv: {#using-uv}
uv add libmata
# Or using pip: {#or-using-pip}
pip3 install libmata
```

### Building from sources (Python) {#building-from-sources-python}

To build from sources first, install the necessary requirements for Python and your
system. We recommend using the virtual environemnt (`venv`) to install and use the library.

Using `uv`:

```shell
uv sync --python 3.13
```

Besides the dependencies of the bindings, `uv sync` installs the `dev` dependency group: the tools to build the bindings
in place, the packages the tests and the notebooks import, and the tools to sync the notebooks and to render the
documentation.

Or using `pip`:

```shell
python3 -m pip install --upgrade pip
make -C bindings/python init

sudo apt -qq update
sudo apt -qq install -y graphviz graphviz-dev
```

`make init` installs the `dev` dependency group (Cython, setuptools and CMake for the in-place build, pytest, and the
packages the tests import) and the bindings with the `pandas` and `plotting` extras. `pip install libmata` alone
installs no runtime dependencies; building it from the sdist when no wheel fits still pulls its build dependencies into
an isolated environment.

Now, you can install the library.

```shell
make -C bindings/python install
```

Finally, you can verify the binding woks as expected by running the test suite:

```shell
make -C bindings/python test
```

The build compiles Mata as a shared library and ships it inside the `libmata` package, where all extension modules load
the same copy. They therefore share Mata's process-wide state, such as the `MATA_DELTA_ALLOCATOR` selection.

## Rust binding {#rust-binding}

Mata offers bindings of its library to Rust in
[`bindings/rust`](https://github.com/VeriFIT/mata/tree/devel/bindings/rust/): the crate
[`mata`](https://crates.io/crates/mata) with a safe API, and the crate [`mata-sys`](https://crates.io/crates/mata-sys),
which builds the library. They need Rust 1.95 or newer besides the requirements of the library. The module `mata::lazy`
(the crate [`mata-lazy`](https://github.com/VeriFIT/mata/tree/devel/bindings/rust/mata-lazy/)) checks combinations of
NFAs and NFTs for emptiness lazily, and the module `mata::logic` (the crate
[`mata-logic`](https://github.com/VeriFIT/mata/tree/devel/bindings/rust/mata-logic/)) decides formulas encoded in
automata on top of it. The same workspace builds the [`mata` command](https://mata.pages.fit.vutbr.cz/), the
command-line interpreter of Mata Script; see
[`bindings/rust/README.md`](https://github.com/VeriFIT/mata/blob/devel/bindings/rust/README.md).

### Installation from crates.io {#installation-from-cratesio}

To add the latest version to a Cargo project, run:

```shell
cargo add mata
```

### Building from sources (Rust) {#building-from-sources-rust}

To build the bindings and run their tests:

```shell
cd bindings/rust
cargo test --workspace --all-features
```

## Getting started {#readme-getting-started}

To get started, we refer to the folder [examples](https://github.com/VeriFIT/mata/tree/devel/examples/) in our repository.
This directory contains examples of various usage in form of:

1. C/C++ example programs. By default, they are built with the library. To run for example the first example:

```shell
./build/examples/example01-simple
```

3. Python example scripts. To run the scripts run the following.

```shell
python3 examples/example01-python-binding.py
```

4. Python Jupyter notebooks. To run the Jupyter notebook, one needs to have jupyter installed as
   a prerequisite. The run the Jupyter notebook, that creates an instance on your local server.
   Navigate to generated link to see the available Jupyter notebooks:

```shell
pip3 install jupyter
jupyter notebook
```

### Using the library {#using-the-library}

The library can be used directly in the C/C++ code. The result of compilation is a static library `libmata.a` by
default, or a shared library `libmata.so` when configured with `-DBUILD_SHARED_LIBS=ON` (not supported on Windows). The
3rd party libraries it depends on (`re2` and `simlib`) are included in the repository and built into
`libmata` itself. The shared library does not export the bundled `re2`, and its soname carries the major and minor
version, because the ABI changes between minor releases.

First import the library in your code. If the library is properly installed, you can use
the standard include.

```cpp
#include <mata/nfa/nfa.hh>
```

We recommend to use the `mata::nfa` namespace for easier usage:

```cpp
using namespace mata::nfa;
```

Start by creating an automaton with fixed number of states.

```cpp
int main() {
    Nfa aut(4);
```

You can set the initial and final states directly using the initializers.

```cpp
    aut.initial = {0, 1};
    aut.final = {2, 3};
```

Further, you can add transitions in form of tripple `(state_from, symbol, targets)`:

```cpp
    aut.delta.add(0, 0, 2);
    aut.delta.add(1, 1, 3);
```

You can verify the state of your automaton by generating the automaton in `.dot` format.

```cpp
    aut.print_to_dot(std::cout);

    return 0;
}
```

We recommend `cmake` for building projects using Mata.
Provided the Mata is installed in the system directories, the `CMakeLists.txt` file for the example may look like:

```cmake
cmake_minimum_required (VERSION 3.23.0)
project (my-project)
set (CMAKE_CXX_STANDARD 20)

# Find an installed Mata, or, if Mata is not installed, fetch the latest version, build it, and make it available in {#find-an-installed-mata-or-if-mata-is-not-installed-fetch-the-latest-version-build-it-and-make-it-available-in}
#  your project. {#your-project}
include(FetchContent)
find_package(mata QUIET)
if(NOT mata_FOUND)
  FetchContent_Declare(
    mata
    GIT_REPOSITORY https://github.com/VeriFIT/mata
    GIT_TAG devel # Branch name, commit hash or a tag.
    GIT_SUBMODULES "" # Explicitly disables submodule initialization/update.
    GIT_SUBMODULES_RECURSE OFF # Ensures submodules are not downloaded recursively.
  )
  FetchContent_MakeAvailable(mata)
endif()

add_executable(my-project
    my-project-source.cc)
target_link_libraries(my-project PUBLIC mata::libmata)
```

### Using the Python binding {#using-the-python-binding}

The python binding is installed (by default) to your local python package repository. You can
either use the binding in your own scripts or in the python interpreter.

You can start using the binding by importing the `libmata` package.

```python
import libmata.nfa.nfa as mata_nfa
```

In your own scripts, we recommend to use the standard guard for running the scripts, as follows.

```python
if __name__ == "__main__":
```

The usage of the binding copies (to certain levels) the usage of the C++ library.

```python
    aut = mata_nfa.Nfa(4)

    aut.initial_states = {0, 1}
    aut.final_states = {2, 3}
    aut.add_transition(0, 0, 2)
    aut.add_transition(1, 1, 3)

    print(aut.to_dot_str())
```

You can either run your scripts directly using `python` or compile it using the `cython` project.

### Using the Rust binding {#using-the-rust-binding}

The API documentation of the Rust binding is on [docs.rs](https://docs.rs/mata). Its usage follows the C++ library:

```rust
use mata::{Error, Nfa, State, Symbol};

fn main() -> Result<(), Error> {
    let mut aut = Nfa::with_states(4);

    aut.add_initial(State::new(0))?;
    aut.add_initial(State::new(1))?;
    aut.add_final(State::new(2))?;
    aut.add_final(State::new(3))?;
    aut.add_transition(State::new(0), Symbol::new(0), State::new(2))?;
    aut.add_transition(State::new(1), Symbol::new(1), State::new(3))?;

    println!("{}", aut.dot());
    Ok(())
}
```

### Benchmarking, profiling {#benchmarking-profiling}

For instructions on how to benchmark and profile Mata, see [BENCHMARKING.md](BENCHMARKING.md).

## Supported Automata Models {#supported-automata-models}

While we try to keep the provided library interface stable, Mata is still a project in its infancy.
Hence, the interface is subject to change.
For further information, see section [Versioning](@ref versioning).

Mata currently supports (non-)deterministic finite automata (NFAs), defined in `include/mata/nfa/`.

> [!WARNING]
> Mata provides an experimental (unstable) support for (non-)deterministic finite transducers (NFTs), defined in `include/mata/nft/`.
> The provided interface may change.

## Versioning {#versioning}

Mata follows the versioning scheme `GENERATION.MAJOR.MINOR`, e.g. `1.2.3` where `1` is the generation number, and `2` the major version, and `3` the minor version.
The `MAJOR` and `MINOR` versions follow loosely the [Semantic Versioning](https://semver.org/) scheme.

- The `GENERATION` number represents our subjective generation of the Mata library.
  Typically, we increment the `GENERATION` number when a substantial change to the library is introduced, such as adding support for new automata models, extensive rewrite of (a part of) the Mata library, or to denote a new scientific paper documenting the latest developments in the Mata library is published, etc.
- Generally, the changes in the `MINOR` version should not break the existing interface, but exceptions might occur.
- The changes in the `MAJOR` version might introduce breaking changes that modify the existing interface and might require changing the code in your projects that use the Mata library.

Mata publishes releases from the `master` branch, and sometimes development releases from the `devel` branch.

## Publications {#publications}

- Chocholatý, D., Fiedor, T., Havlena, V., Holík, L., Hruška, M., Lengál, O., & Síč, J. (2023). [Mata, a Fast and Simple Finite Automata Library](https://doi.org/10.1007/978-3-031-57249-4_7). In _Proc. of TACAS'24_, volume 14571 of LNCS, pages 130-151, 2024. Springer.
  - Chocholatý, D., Fiedor, T., Havlena, V., Holík, L., Hruška, M., Lengál, O., Síč, J.: [A replication package for reproducing the results of paper “Mata: A fast and simple finite automata library”](https://doi.org/10.5281/zenodo.10044515) (Oct 2023).

## Contributing {#readme-contributing}

Please refer to our [contributing guidelines](CONTRIBUTING.md).

## Links {#links}

- Project (origin) repository: <https://github.com/verifit/mata>
- Issue tracker: <https://github.com/verifit/mata/issues>
  - In case of some sensitive bugs (like security vulnerabilities),
    please contact us directly, instead of using issue tracker.
    We value your effort to improve the security and privacy of this project!
- Website: <https://verifit.github.io/mata/>
- Project documentation: <https://verifit.github.io/mata/master/docs/>
- Playground: <https://verifit.github.io/mata/master/playground/>
- Jupyter notebooks demonstrating `mata` usage: <https://github.com/VeriFIT/mata/tree/devel/examples/notebooks>
  - [Example 01: WS1S Logic](https://github.com/VeriFIT/mata/tree/devel/examples/notebooks/example-01-ws1s-formulae.ipynb)
  - [Example 02: ReDoS Attacks](https://github.com/VeriFIT/mata/tree/devel/examples/notebooks/example-02-redos-attacks.ipynb)
  - [Example 03: Exploring Maze](https://github.com/VeriFIT/mata/tree/devel/examples/notebooks/example-03-exploring-maze.ipynb)

Also, check out our research group focusing on program analysis, static and dynamic analysis,
formal methods, verification and many more:
<http://www.fit.vutbr.cz/research/groups/verifit/index.php.en>.

## Licensing {#licensing}

The code of Mata is licensed under MIT licence. See [LICENSE](LICENSE).

The folder [`3rdparty/`](3rdparty) contains 3rd party applications licensed under their own licences, included with the code.

## Contacts {#contacts}

See [AUTHORS.md](https://github.com/VeriFIT/mata/blob/devel/AUTHORS.md).

## Acknowledgements {#acknowledgements}

We thank for the support received from the Brno University of Technology
([BUT FIT](https://www.fit.vutbr.cz/)).

<!-- Development of this tool has been supported by the following projects: ???. -->

This tool as well as the information provided on this web page reflects only the author's view and no organization is
responsible for any use that may be made of the information it contains.

## Branches {#readme-branches}

See [branches](@ref readme-branches).
