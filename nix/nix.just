# Nix flake of the Mata library: formatting, checks, packages, and development shells.
#
# All recipes run in the repository root, where the flake lives.

set working-directory := '..'

# Format the whole repository with treefmt.
[default]
fmt *ARGS:
	nix fmt {{ ARGS }}

# Evaluate and build all flake outputs.
check:
	nix flake check

# Build a flake package, e.g. 'just nix build mata-py'.
build PACKAGE="default":
	nix build '.#{{ PACKAGE }}'

# Enter a development shell, e.g. 'just nix develop clang'.
develop SHELL="default":
	nix develop '.#{{ SHELL }}'

# Run CMD in the default development shell, like 'nix develop --command CMD'. Its environment is kept in
# 'build/dev-shell' of the main checkout, for all workspaces, until a file that defines the shell changes. Nix itself
# evaluates the flake again for every call in a working copy with changes, which takes seconds.
[no-cd]
[positional-arguments]
run +CMD:
	#!/usr/bin/env bash
	set -euo pipefail
	root="$(git rev-parse --show-toplevel)"
	cache="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/build/dev-shell"
	key="$(cd "$root" && cat flake.nix flake.lock nix/* uv.lock pyproject.toml bindings/python/pyproject.toml | sha256sum)"
	key="${key%% *}"
	if [[ ! -e "$cache/$key.sh" ]]; then
		mkdir -p "$cache"
		# The profile keeps the packages of the shell from being garbage collected.
		nix print-dev-env --profile "$cache/$key" "$root" > "$cache/$key.sh.$$"
		mv "$cache/$key.sh.$$" "$cache/$key.sh"
		find "$cache" -mindepth 1 -mtime +30 -delete
	fi
	exec bash "$root/nix/run-in-env.sh" "$cache/$key.sh" "$@"

# Update all flake inputs.
update:
	nix flake update
