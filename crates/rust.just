# The library Mata in Rust.
#
# States have 32 bits by default, and 64 bits with all features.

import '../just/common.just'

# All features that leave the states at 32 bits.
FEATURES := '--features mata/serde,mata-cli/web,mata-lazy/regex,mata-lazy/rustfst'

# Build all crates.
build:
	cargo build --workspace {{ FEATURES }} --jobs '{{ JOBS }}'

# Run the tests of all crates with states of 32 and of 64 bits.
test:
	cargo test --workspace {{ FEATURES }} --jobs '{{ JOBS }}'
	cargo test --workspace --all-features --jobs '{{ JOBS }}'

# Check the formatting and run Clippy.
lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --all-features --jobs '{{ JOBS }}' -- -D warnings
	cargo clippy --workspace --all-targets --jobs '{{ JOBS }}' -- -D warnings

# Write the C++ code of the bridges after a change of a bridge in 'mata-cpp' or of the version of 'cxx'.
bridges:
	WRITE_BRIDGES=1 cargo test -p mata-cpp --test bridges --jobs '{{ JOBS }}'

# Build the HTML reference of the crates into 'target/doc/'.
docs:
	cargo doc --workspace --no-deps {{ FEATURES }} --jobs '{{ JOBS }}'

# Build all crates and run their tests.
[default]
check: build test

# Remove the build artifacts.
clean:
	cargo clean

# Package the crates for crates.io and build the packages, as 'cargo publish' does. ARGS go to 'cargo package'.
package *ARGS:
	cargo package --workspace --jobs '{{ JOBS }}' {{ ARGS }}

# Publish the crates to crates.io; raise their versions first, also in the workspace 'Cargo.toml'. ARGS go to 'cargo publish'.
publish *ARGS:
	cargo publish --workspace --jobs '{{ JOBS }}' {{ ARGS }}
