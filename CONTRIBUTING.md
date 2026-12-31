# Contributing guidelines {#contributing}

Thank you for your interest in contributing to `mata`.

We welcome contributions from the community and appreciate your help in improving this project.

For information on contributing to the Python bindings, refer to [`bindings/python/CONTRIBUTING.md`](https://github.com/VeriFIT/mata/blob/devel/bindings/python/CONTRIBUTING.md).

## Getting started {#getting-started}

1. If you'd like to contribute to the Mata project, please [fork the repository](https://github.com/VeriFIT/mata/fork).
2. Clone your fork locally:

   ```shell
   git clone https://github.com/YOUR_USERNAME/mata.git
   cd mata
   ```

3. Create a new feature branch.
4. Build the project.
   Refer to [README#Building and installing from sources](README.md#building-and-installing-from-sources) for instructions
   on how to build the project from sources.
5. Commit the changes and push to your fork.
6. Finally, [create a new pull request](https://github.com/VeriFIT/mata/compare).
   Open the PR against **`master`** if the PR is a simple fix or new feature that **does not break the userland**.
   Open the PR against **`devel`** if the PR contains **breaking changes** or is a part of a **multi-PR effort** that
   needs longer to prepare before a new stable release.
   When opening a PR, either set its status to `Open` (the default behaviour) when you want the PR to be immediately
   up for review, or set its status to `Draft` when the PR is work-in-progress, and you do not want the PR to be
   reviewed yet.
   When the draft PR is finished and ready for review, switch the status to `Open` to indicate we should review the PR.
   Drafts run only a short set of the code checks on Linux; marking the PR as ready runs all of them, including macOS
   and Windows. To save CI time, keep the PR a draft until you do not expect to push more changes. Changes to the
   website, the playground or the documentation of the bindings also build the website, for drafts too.
   Optionally, you can tag `@Adda0` (and any other contributors you explicitly want to review the PR) to request the
   review directly, be it an open PR or a draft.

## Getting Help {#getting-help}

In case you run into some unexpected behaviour, error or anything suspicious, either contact us directly through mail or
[create a new issue](https://github.com/VeriFIT/mata/issues/new/choose).
When creating a new issue, please, try to include everything necessary for us to know (such as the version, operating
system, etc.) so we can successfully replicate the issue.

- Check the [wiki](https://github.com/VeriFIT/mata/wiki) for detailed documentation.
- Look at existing issues and discussions for similar problems or questions.
- Feel free to ask questions in new issues or discussions.

## Bug Fixes {#bug-fixes}

**Bug fix pull requests are always welcome.**
If you have found a bug and have a fix for it, feel free to submit a pull request directly.
Please include:

- A clear description of the bug you're fixing.
- Steps to reproduce the issue (if applicable).
- Your solution and why it fixes the problem.

## New Features {#new-features}

For new features, we prefer a discussion-first approach:

1. **Open an issue first** to discuss the feature and potential implementations.
2. Wait for feedback from maintainers and the community.
3. Implement the agreed-upon design.
4. Submit a pull request with the implementation.

This process helps ensure that:

- The feature aligns with the project's goals.
- We avoid duplicate work.
- The implementation follows the project's patterns and conventions.

Before working on a performance or design change, check
[docs/experiments/](https://github.com/VeriFIT/mata/blob/devel/docs/experiments/README.md): it records experiments
that did not make it into the code, with their results and when they would be worth revisiting. When your own
experiment does not land, add a record there.

## Pull Request Process {#pull-request-process}

1. Ensure your code builds successfully.
2. (Optional) Submit your pull request with screenshots (if applicable).

### Commit messages {#commit-messages}

Commit subjects follow the format `scope[,scope...]: +tag [+tag...] Message`, e.g.,
`nfa: +perf Store the element and set metadata of Hopcroft's refinable partition together`.

- **scope**: the affected part of the project (e.g., `nfa`, `nft`, `alphabet`, `python`, `rust`, `docs`, `ci`).
- **tag**: the kind of change: `+feat`, `+fix`, `+perf`, `+refactor`, `+test`, `+docs`, `+fmt`, `+lint`, `+chore`.
- **Message**: an imperative sentence starting with a capital letter, without a trailing period.

### Referencing issues {#referencing-issues}

In commit messages and pull request descriptions, use `Part of #<issue>` when the change resolves an issue only
partially. Use a closing keyword (`Fixes #<issue>`, `Resolves #<issue>`, `Closes #<issue>`, etc.) only when the change
resolves the whole issue completely, including all its optional tasks, as GitHub closes the issue on merge.

## Code and design style {#code-and-design-style}

Mata is built around the idea of providing a clean high-level API, but allowing users to access low-level details
when needed, for example for performance optimizations.

Follow standard C++ conventions and formatting.

### Code Formatting {#code-formatting}

Do not forget to format your code.
This project uses [treefmt](https://github.com/numtide/treefmt) to format the code.

#### With Nix {#with-nix}

```shell
nix fmt
```

#### Without Nix {#without-nix}

Install `treefmt` and the required formatters, then run:

```shell
treefmt
```

For required formatters, refer to [.treefmt.toml](.treefmt.toml).

### Naming Conventions {#naming-conventions}

- **private** attributes of classes/structs should use `snake_case_` (note the trailing `_`).
- **public but internal** attributes of classes/structs should use `snake_case_` (note the trailing `_`).
  Used for attributes that are public for expert users, but may break the userland if used incorrectly.
  Useful for low-level optimizations.
- **public** attributes of classes/structs should use `snake_case` (no trailing `_`).
- `snake_case` is to be used in context of:
  - variables, and
  - functions / class methods (which are neither constructors nor destructors).
- `UpperCamelCase` is to be used in the context of:
  - class/structure names,
  - aliases of types created using `using`,
  - constructors and destructors, and
  - elements of the type `enum` (prefer using `enum class`).

### TODO and similar message format {#todo-and-similar-message-format}

When commenting on a future TODO, an unresolved issue to be fixed, a bug or an unresolved note which is to be
resolved later on, use one of the following comment formats:

```cpp
// TODO: <message>.
// FIXME: <message>.
// BUG: <message>.
// NOTE: <message>.
```

For normal, permanent comments, `// NOTE:` should not be used (use just `// <message>.` instead).
Use `// NOTE:` only when specifically making a note supposed to be resolved later on
and which is to be removed afterwards.

Optionally, to limit the scope of the comment, `// TYPE(<scope>): <message>` can be used, e.g., `// TODO(nfa): Add a
new function.`.

### Code quality {#code-quality}

If possible, go over the code and extract all repeatedly computed code in {for, while, do-while} loop bodies,
but also in loop declarations (headers) such as:

```cpp
for (auto it{ xyz.begin() }; it < xyz.end(); it++)
```

to:

```cpp
for (auto it{ xyz.begin() }, xyz_end{ xyz.end() }; it < xyz_end ; ++it)
// Note: Using prefix is more performant. Use whenever possible.
```

or (if the iterated variable and the end condition variable are not of the same data type, or you want to make the
condition variable explicitly `const`):

```cpp
const auto xyz_end{ xyz.end() };
for (auto it{ xyz.begin() }; it < xyz_end ; ++it) // Note: Using prefix is more performant. Use whenever possible.
```

### The Rust part {#the-rust-part}

The operations of Mata are written in Rust. [`crates/README.md`](https://github.com/VeriFIT/mata/blob/devel/crates/README.md#crates) lists the crates. The C++ code in `bindings/cpp/src` calls them through the crate `mata-cpp`, whose documentation in [`bindings/cpp/mata-cpp/src/lib.rs`](https://github.com/VeriFIT/mata/blob/devel/bindings/cpp/mata-cpp/src/lib.rs) explains how a call gets to Rust and back.

To add an operation or a parameter:

1. Write the algorithm in `mata-core` or in a crate around it, and test it in the folder `tests` of that crate. Where this folder has a subfolder with a `main.rs`, a new file needs a line there, or it never runs.
2. Add a function to a bridge in `bindings/cpp/mata-cpp/src`. Most operations need one for automata over symbols and one for automata over intervals. A new module needs a line in `lib.rs`.
3. Run `just rust bridges` and commit the C++ code that it writes to `bindings/cpp/src/ffi/bridge`. A build with old files can succeed and pass wrong arguments. The tests of `mata-cpp` find such files, but those of the C++ library do not.
4. Declare and document the C++ function in `bindings/cpp/include/mata`, define it in `bindings/cpp/src`, and test it in `bindings/cpp/tests`.
5. If Python should have it too, follow [the guide of the binding](https://github.com/VeriFIT/mata/blob/devel/bindings/python/CONTRIBUTING.md).
6. Run `just rust lint`, `just rust` and `just tests-cpp`. The first two cover states with 32 and with 64 bits. For the C++ tests with 64 bits, run `make release MATA_STATE_BITS=64 BUILD_DIR=build-64` and `make test BUILD_DIR=build-64`.

### Testing {#testing}

- Write unit tests for multiple cases, including edge cases.
- Do not test for a specific automaton structure (specific states, transition, initial/final states being present, etc.).
  Test for the expected properties: e.g., when testing `determinize()`, do **not** test whether the result automaton has
  6 states and the state 2 is final, state 3 has a transition over 'a' to state 4, etc; instead, test whether the result
  automaton satisfies the property of being deterministic (for no state, there are more than 1 outgoing transitions over
  the same symbol).

## Development Tips {#development-tips}

- To work on several changes at once, `just workspace <name>` creates a separate working copy with builds of its own in
  `.workspaces/<name>`, based on `devel`. `just workspace-remove <name>` removes it together with its builds, and
  `just workspaces` lists which ones have nothing unmerged.
- `just nix run <command>` runs a command in the Nix development shell like `nix develop --command`, but starts faster in
  a working copy with changes.
- Run commands that keep several CPUs busy for long, such as the whole test suite, with `just heavy <slots> <command>`,
  so that they share the CPUs with the other builds on the machine.
- The main entry point is `bindings/cpp/include/mata/nfa/nfa.hh`, `bindings/cpp/include/mata/nft/nft.hh`, etc. For the algorithms, it is `crates/mata-core/src/lib.rs`.
- While editing C++ code, `just cpp syntax` checks that the changed sources and headers compile without building them.
  It also takes the files to check: `just cpp syntax bindings/cpp/src/nfa/operations.cc`. Build and run the tests before committing.

<!-- TODO: - Set `DEBUG=1` environment variable for printing debug messages to `debug.log` file -->

## For maintainers {#for-maintainers}

The information in this section concerns only maintainers of the project.

Use `python3 misc/pr-triage.py 123 124` with an authenticated `gh` to list review threads, review-body findings, reviewed
commits, and CI outcomes without changing the pull requests. Add `--repo OWNER/REPO` to query another repository or to
override `gh`'s current repository. Finding links open the original reviews; the command does not print their bodies.

### Versioning during PR merge {#versioning-during-pr-merge}

By default (or when using a tag `#minor`), each merge automatically increases the `minor` version of the library
(i.e., `v0.0.0 -> v0.0.1` ).
This can be overruled by using either tag `#major` (increasing the major version, i.e., `v0.1.0 -> v0.2.0`) or `#generation`
(increasing the generation version, i.e., `v0.0.0 -> v1.0.0`).
This tag is specified in the merge message.

Generally, it is recommended to use `#major` for changes that introduces backward-incompatible changes for people that
used previous versions, and `#generation` only when tagging a new generation of the library.
For bug-fixes, performance fixes or refactoring, `#minor` version bump is recommended.

---

Thank you for contributing to Mata!
