#!/usr/bin/env bash
# Checks and then times operations of mata-core-bench on a corpus, one operation after the other:
# a --check-only run with a short timeout, then a timing run (with the libmata-vs-libmata control) that
# skips the runs which timed out in the check.
#
#   measure.sh BINARY CORPUS RESULTS_DIR OP...
#
# Environment: JOBS (default 8), CAP (runs per family, default 150), CHECK_TIMEOUT (10 s),
# TIME_TIMEOUT (120 s). Run it under automata-lib-bench's scripts/cpu_slots.py so that the workers get
# CPUs of their own.
set -euo pipefail
binary=$1 corpus=$2 results=$3
shift 3
here=$(dirname "$0")
mkdir -p "$results"
for op in "$@"; do
	python3 "$here/bench.py" --binary "$binary" run --corpus "$corpus" --op "$op" \
		--out "$results/check-$op.jsonl" --cap "${CAP:-150}" --check-only --timeout "${CHECK_TIMEOUT:-10}" \
		--jobs "${JOBS:-8}"
	python3 "$here/bench.py" --binary "$binary" run --corpus "$corpus" --op "$op" \
		--out "$results/time-$op.jsonl" --cap "${CAP:-150}" --control --timeout "${TIME_TIMEOUT:-120}" \
		--jobs "${JOBS:-8}" --skip-timeouts-from "$results/check-$op.jsonl"
done
