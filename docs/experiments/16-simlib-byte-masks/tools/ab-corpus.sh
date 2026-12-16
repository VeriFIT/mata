#!/usr/bin/env bash
# usage: ab-corpus.sh <label> <binary> [timeout_s] — run the reduce corpus with <binary>,
# per instance: wall time + result states/transitions. Writes .tmp/corpus-<label>.tsv
# Environment: ALB_ROOT (automata-lib-bench checkout, default ../../automata-lib-bench next to this repo).
set -e
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
cd "$repo"
if [ -z "$ALB_ROOT" ]; then
  for d in "$repo/.." "$repo/../.." "$repo/../../.."; do
    if [ -d "$d/automata-lib-bench" ]; then ALB_ROOT="$d/automata-lib-bench"; break; fi
  done
fi
label="$1"
bin="$2"
tmo="${3:-120}"
out=".tmp/corpus-$label.tsv"
echo -e "instance\ttime_s\tstates\ttransitions" > "$out"
shopt -s nullglob
  for f in "$ALB_ROOT"/.workspaces/nft-ab/benchmarks/nfa-bench/benchmarks/nft/*/reduce/*.mata; do
  name=$(basename "$f")
  # 124 = timeout; any other failure is recorded as FAIL, not a timeout
  set +e
  timeout "$tmo" /usr/bin/time -o .tmp/c.time -f "%e" "$bin" --keep=1 --then=reduce "$f" > .tmp/c.out 2> .tmp/c.err
  rc=$?
  set -e
  if [ "$rc" -eq 124 ]; then
    echo -e "$name\tTO\t\t" >> "$out"
    continue
  fi
  if [ "$rc" -ne 0 ]; then
    echo -e "$name\tFAIL$rc\t\t" >> "$out"
    continue
  fi
  st=$(grep -oP 'states: \K[0-9]+' .tmp/c.out | head -1)
  tr=$(grep -oP 'transitions: \K[0-9]+' .tmp/c.out | head -1)
  echo -e "$name\t$(cat .tmp/c.time)\t$st\t$tr" >> "$out"
done
echo "done $label"
