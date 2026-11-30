# Mata Script examples: run them and compare their outputs with the expected ones (see README.md).

import '../../just/common.just'

# The `mata` command the recipes build and run.
MATA := ROOT / "bindings/rust/target/release/mata"

# Build the `mata` command in release mode.
build:
	cargo build --manifest-path '{{ ROOT }}/bindings/rust/Cargo.toml' --release --package mata-cli --jobs '{{ JOBS }}'

# Run every example, or the given SCRIPTS, and compare their outputs with the .out files.
[default]
check *SCRIPTS: build
	./run.sh --mata '{{ MATA }}' {{ SCRIPTS }}

# Write the current outputs of every example, or of the given SCRIPTS, into their .out files.
update *SCRIPTS: build
	./run.sh --mata '{{ MATA }}' --update {{ SCRIPTS }}
