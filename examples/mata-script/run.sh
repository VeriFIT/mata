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

cd "$(dirname "${BASH_SOURCE[0]}")"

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
if ((${#scripts[@]} == 0)); then
	scripts=(*.matasc)
fi
# An absolute path, so that the command still resolves once the runs `cd` elsewhere.
if [[ "$mata" == */* ]]; then
	mata="$(realpath "$mata")"
fi

# The output of every run of one script: each run's arguments, its standard output, and its exit status.
run_all() {
	local script="$1"
	local -a runs=()
	mapfile -t runs < <(sed --quiet 's/^; run: //p' "$script")
	if ((${#runs[@]} == 0)); then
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
