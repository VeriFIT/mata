#!/usr/bin/env bash
# Runs every Mata Script example and compares its output with the expected one.
#
#   run.sh [--update] [--mata PATH] [SCRIPT…]
#
# A script runs once for each of its `; run: ARGUMENTS` lines, with ARGUMENTS after the script on the command line,
# or once without arguments when it has none. Runs happen in this directory, so paths in ARGUMENTS are relative to it.
# The standard output and exit status of all runs of `NAME.matasc` are compared with `NAME.out`; `--update` writes
# them there instead. `--mata` selects the `mata` command (default: `mata` from PATH).
set -euo pipefail

mata=mata
update=false
scripts=()
while (($#)); do
	case "$1" in
	--update) update=true ;;
	--mata)
		mata="$2"
		shift
		;;
	*) scripts+=("$1") ;;
	esac
	shift
done
# Resolving slash-containing `mata` paths before the script changes directory; bare names stay on PATH.
if [[ "$mata" == */* ]]; then
	if ! mata="$(realpath -e "$mata")"; then
		printf 'run.sh: --mata path cannot be resolved\n' >&2
		exit 2
	fi
fi

cd "$(dirname "${BASH_SOURCE[0]}")"

# Fail fast when the selected executable is not usable, so a typo under `--update` cannot replace every expected
# output with a shell error and report success.
if [[ "$mata" == */* ]]; then
	if [[ ! -x "$mata" ]]; then
		printf 'run.sh: --mata %s is not an executable file\n' "$mata" >&2
		exit 2
	fi
elif ! command -v "$mata" >/dev/null 2>&1; then
	printf 'run.sh: --mata %s was not found on PATH\n' "$mata" >&2
	exit 2
fi

if ((${#scripts[@]} == 0)); then
	scripts=(*.matasc)
fi

# The output of every run of one script: each run's arguments, its standard output, and its exit status.
run_all() {
	local script="$1"
	local -a runs=()
	local declarations
	# Capture `sed` first: process substitution (`mapfile < <(...)`) would swallow a read failure and masquerade
	# as "no declarations", producing a golden `<script>.out` that records the CLI usage error.
	if ! declarations="$(sed --quiet 's/^; run: //p' "$script")"; then
		printf 'run.sh: cannot read run declarations from %s\n' "$script" >&2
		return 2
	fi
	# Command substitution strips trailing newlines, which would lose a trailing empty `; run: ` declaration.
	#  A trailing sentinel line (a byte no declaration can contain) keeps it; drop the sentinel afterwards.
	#  An empty capture means no `; run:` lines: run once without arguments.
	local -a runs=()
	if [[ -n "$declarations" ]]; then
		mapfile -t runs <<<"$declarations"$'\n\x01'
		unset 'runs[${#runs[@]}-1]'
	else
		runs=("")
	fi
	local arguments
	for arguments in "${runs[@]}"; do
		local -a words=()
		read -r -a words <<<"$arguments"
		echo "\$ mata script run $script${arguments:+ $arguments}"
		local status=0
		"$mata" script run "$script" "${words[@]}" 2>&1 || status=$?
		echo "[exit $status]"
	done
}

failed=0
for script in "${scripts[@]}"; do
	expected="${script%.matasc}.out"
	actual="$(run_all "$script")"
	if $update; then
		printf '%s\n' "$actual" >"$expected"
		echo "updated $expected"
	elif [[ ! -f "$expected" ]]; then
		echo "FAIL $script: no $expected; run with --update to create it"
		failed=1
	elif diff --unified "$expected" <(printf '%s\n' "$actual") >/dev/null; then
		echo "ok   $script"
	else
		echo "FAIL $script"
		diff --unified --label "$expected" --label "actual" "$expected" <(printf '%s\n' "$actual") || true
		failed=1
	fi
done
exit "$failed"
