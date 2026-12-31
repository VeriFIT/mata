#!/usr/bin/env -S just --justfile

# Root justfile of the Mata library. Every subdirectory owns its recipes in '<dir>/<dir>.just' and is
# imported here as a submodule. Run a module recipe as 'just tests-cpp run release', a module default
# recipe as 'just docs', and list the recipes of a single module as 'just --list tests-cpp'.

import 'just/common.just'

mod bench 'tests-integration/tests-integration.just'
mod bindings 'bindings/bindings.just'
mod cpp 'bindings/cpp/cpp.just'
mod docs 'docs/docs.just'
mod examples 'examples/examples.just'
mod nix 'nix/nix.just'
mod rust 'crates/rust.just'
mod site 'site/site.just'
mod tests-cpp 'bindings/cpp/tests/tests.just'

alias t := test
alias tc := tests-cpp
alias tp := bindings::python
alias tr := rust
alias ti := bench::performance
alias b := cpp::build
alias w := tests-cpp::wip
alias vc := tests-cpp::callgrind
alias d := docs::build
alias f := nix::fmt
alias r := release
alias rd := release-debuginfo
alias l := lint
alias u := update
alias c := clean
alias h := help

# 'tests-cpp::check' runs through the root justfile, as a dependency would join ARGS into a single argument.
# Run the whole test suite: C++ unit tests in debug and release mode, the Python bindings, the Rust crates, and notebooks.
[default]
[positional-arguments]
test *ARGS:
	{{ JUST }} tests-cpp::check "$@"
	{{ JUST }} bindings::test
	{{ JUST }} rust::check
	{{ JUST }} examples::notebooks::run

# Build everything: the C++ project, the Rust crates, all language bindings, and the documentation. MODE is 'debug', 'release', or 'release-debuginfo'.
build MODE=BUILD_MODE: (cpp::build MODE) rust::build bindings::build docs::build

# Build the whole project in release mode.
release: (cpp::build "release")

# Build the whole project in release mode with debug information.
release-debuginfo: (cpp::build "release-debuginfo")

# Run project linters.
lint *ARGS: (cpp::lint BUILD_MODE ARGS)

# Remove the build artifacts of the project, the bindings, and the documentation.
clean: cpp::clean rust::clean bindings::clean docs::clean site::clean

# Create a workspace with its own working copy and builds in '.workspaces/NAME' of the main checkout, starting at BASE.
# It is a jj workspace when the main checkout uses jj, and a Git worktree with a detached HEAD otherwise.
[positional-arguments]
workspace NAME BASE='':
	#!/usr/bin/env bash
	set -euo pipefail
	name="$1" base="$2"
	[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || { echo "error: invalid workspace name '$name'" >&2; exit 1; }
	main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
	path="$main/.workspaces/$name"
	[[ ! -e "$path" ]] || { echo "error: '$path' already exists" >&2; exit 1; }
	mkdir -p "$main/.workspaces"
	if [[ -d "$main/.jj" ]] && command -v jj >/dev/null; then
		jj workspace add --name "$name" --revision "${base:-devel@origin}" "$path"
	else
		git -C "$main" worktree add --detach "$path" "${base:-origin/devel}"
	fi
	echo "Created '$path'. Work there in its own development shell: cd '$path' && nix develop"

# Remove the workspace NAME created by 'just workspace', including its builds and other ignored files. Commits are kept;
# uncommitted changes are kept as a commit by jj, while Git refuses to remove the workspace.
[positional-arguments]
workspace-remove NAME:
	#!/usr/bin/env bash
	set -euo pipefail
	name="$1"
	[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || { echo "error: invalid workspace name '$name'" >&2; exit 1; }
	main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
	path="$main/.workspaces/$name"
	[[ -d "$path" ]] || { echo "error: no workspace '$path'" >&2; exit 1; }
	if [[ -d "$path/.jj" ]]; then
		# Snapshots the working copy, so that uncommitted changes survive as a commit.
		change="$(jj -R "$path" log --no-graph --revisions '@ ~ empty()' --template 'change_id.short()')"
		jj -R "$main" --ignore-working-copy workspace forget "$name"
		rm -rf -- "$path"
		git -C "$main" worktree prune
		[[ -z "$change" ]] || echo "The uncommitted changes are kept in the jj change '$change'."
	else
		git -C "$main" worktree remove "$path"
	fi

# List the workspaces in '.workspaces' and the entries of '.tmp' in which nothing changed for DAYS days. With '--apply',
# also remove them; '.workspaces' entries that 'just workspace' did not create and '.tmp' entries with a repository or a
# worktree inside, which may have uncommitted changes, are only listed.
[positional-arguments]
clean-old DAYS='30' APPLY='':
	#!/usr/bin/env bash
	set -euo pipefail
	days="$1" apply="$2"
	[[ "$days" =~ ^[0-9]+$ ]] || { echo "error: DAYS must be a number, got '$days'" >&2; exit 1; }
	[[ -z "$apply" || "$apply" == --apply ]] || { echo "error: unknown option '$apply'" >&2; exit 1; }
	main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
	here="$(git rev-parse --show-toplevel)"
	for entry in "$main"/.workspaces/* "$main"/.tmp/*; do
		[[ -e "$entry" && "$entry" != "$here" ]] || continue
		# Version control touches its own files in every workspace, so they say nothing about its use.
		recent="$(find "$entry" \( -name .jj -o -name .git \) -prune -o -newermt "$days days ago" -print -quit)"
		[[ -z "$recent" ]] || continue
		note=''
		if [[ "$entry" == "$main"/.workspaces/* && ! -d "$entry/.jj" && ! -f "$entry/.git" ]]; then
			note=' (not a workspace, kept)'
		elif [[ "$entry" == "$main"/.tmp/* && -n "$(find "$entry" \( -name .jj -o -name .git \) -print -quit)" ]]; then
			note=' (contains a repository, kept)'
		fi
		# The tools of macOS have no long options.
		echo "$(du -sh "$entry" | cut -f1) ${entry#"$main"/}$note"
		[[ -n "$apply" && -z "$note" ]] || continue
		case "$entry" in
			"$main"/.workspaces/*)
				'{{ just_executable() }}' --justfile '{{ justfile() }}' workspace-remove "${entry##*/}" ||
					echo "kept ${entry#"$main"/}" >&2 ;;
			*) rm -rf -- "$entry" ;;
		esac
	done
	[[ -n "$apply" ]] || echo "Nothing was removed. Remove all of the above with 'just clean-old $days --apply'."

# List the workspaces in '.workspaces' with their unmerged commits and pull requests, to see which can be removed.
# 'removable': all commits are in 'devel@origin' or in a merged pull request, there are no uncommitted changes, no
# process runs in the workspace, and nothing changed there for a day. Nothing is removed.
workspaces:
	#!/usr/bin/env bash
	set -euo pipefail
	main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
	merged="$(gh pr list --state merged --limit 500 --json number,headRefOid,headRefName \
		--jq '.[] | "\(.headRefOid) \(.number) \(.headRefName)"')" ||
		{ echo "warning: cannot list the merged pull requests" >&2; merged=''; }
	# The working directories of processes, at least the one of this shell. macOS has no '/proc'.
	if [[ -d /proc/self ]]; then
		used="$(readlink /proc/[0-9]*/cwd 2>/dev/null || true)"
	else
		used="$(lsof -w -d cwd -F n 2>/dev/null | sed -n 's/^n//p' || true)"
	fi
	for path in "$main"/.workspaces/*/; do
		path="${path%/}"
		if [[ -d "$path/.jj" ]]; then
			# Without '--ignore-working-copy', so that uncommitted changes count as a commit.
			commits="$(jj -R "$path" log --no-graph --revisions 'devel@origin..@ ~ empty()' --template 'commit_id ++ "\n"' \
				2>&1)" || { echo "unknown    ${path##*/}: ${commits%%$'\n'*}"; continue; }
			names="$(jj -R "$path" --ignore-working-copy log --no-graph --revisions 'devel@origin..@' \
				--template 'local_bookmarks.map(|b| b.name()).join("\n") ++ "\n"')"
		elif [[ -e "$path/.git" ]]; then
			# With merge commits, as they can have conflict resolutions that are in neither parent.
			commits="$(git -C "$path" rev-list origin/devel..HEAD)"
			[[ -z "$(git -C "$path" status --porcelain)" ]] || commits+=$'\nuncommitted'
			names="$(git -C "$path" branch --show-current)"
		else
			echo "unknown    ${path##*/}: not a workspace"; continue
		fi
		# A merged pull request covers its head and all commits before it.
		pr=''
		while read -r oid number name; do
			[[ -n "$oid" ]] || continue
			if [[ "$commits" == *"$oid"* ]]; then
				pr=", #$number merged"
				commits="$(grep --invert-match --line-regexp --fixed-strings \
					--file=<(git -C "$main" rev-list "$oid") <<< "$commits" || true)"
			elif [[ -z "$pr" ]] && grep --quiet --line-regexp --fixed-strings -- "$name" <<< "$names"; then
				pr=", #$number merged with other commits"
			fi
		done <<< "$merged"
		count="$(grep --count . <<< "$commits" || true)"
		notes="$count unmerged commits$pr"
		state='removable'
		[[ "$count" == 0 ]] || state='unmerged '
		if [[ $'\n'"$used"$'\n' == *$'\n'"$path"[/$'\n']* ]]; then state='in use   '; fi
		if [[ "$state" == removable && -n "$(find "$path" \( -name .jj -o -name .git \) -prune -o -newermt '1 day ago' \
			-print -quit)" ]]; then state='recent   '; fi
		if [[ "$state" == removable && -z "$used" ]]; then state='unknown  ' notes+=', cannot list the processes'; fi
		echo "$state  $(du -sh "$path" | cut -f1)  ${path##*/}: $notes"
	done
	echo "Remove one with 'just workspace-remove NAME'."

# Run CMD, which keeps SLOTS CPUs busy, once that many compile slots are free. All builds of the user share the slots.
# CMD gets JOBS and the like set to SLOTS. For tests and other long commands, but not for measurements, which claim
# their CPUs with 'scripts/cpu_slots.py' of automata-lib-bench. Example:
# just heavy 4 ctest --test-dir build/release/g++ --parallel 4
[no-cd]
[positional-arguments]
heavy SLOTS +CMD:
	#!/usr/bin/env bash
	set -euo pipefail
	[[ -n "${CCACHE_PREFIX:-}" ]] || { echo "error: run this in the Nix development shell" >&2; exit 1; }
	exec "$CCACHE_PREFIX" --slots="$@"

# TODO: Implement.
ci:
	@! echo "Unimplemented"

# List all recipes, including the recipes of all modules.
help:
	@just --list --list-submodules --justfile '{{ justfile() }}'

# Update everything that can be updated: flake inputs, Python dependencies, and Git submodules.
update: nix::update uv-update submodules-update

# Update the Git submodules to the current tip of their tracked upstream branch.
submodules-update:
	git submodule update --init --remote --recursive

# Update and synchronize the locked Python dependencies of the workspace. The Nix development shell builds its
# environment from uv.lock instead, so there, re-enter the shell.
uv-update:
	uv lock --upgrade
	{{ if env("UV_PROJECT_ENVIRONMENT", "") =~ '^/nix/store/' { "echo 'Re-enter the Nix development shell to install the updated uv.lock.'" } else { "uv sync" } }}
