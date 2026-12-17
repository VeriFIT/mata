#!/usr/bin/env bash
# usage: ab-pairs.sh <base-binary> <candidate-binary> [rounds] [input.mata] — interleaved base/candidate reduce runs,
# each on 6 idle CPUs of its own claimed by automata-lib-bench's scripts/cpu_slots.py; appends
# "<round> <base|candidate> <seconds>" to .tmp/ab-pairs.txt
# Environment: ALB_ROOT (automata-lib-bench checkout with the nfa-bench submodule; default: the first
# automata-lib-bench directory found next to this repository or above it).
set -e
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
cd "$repo"
if [ -z "$ALB_ROOT" ]; then
  for d in "$repo/.." "$repo/../.." "$repo/../../.."; do
    if [ -d "$d/automata-lib-bench" ]; then ALB_ROOT="$d/automata-lib-bench"; break; fi
  done
fi
base="$1"
cand="$2"
rounds="${3:-4}"
IN="${4:-$ALB_ROOT/benchmarks/nfa-bench/benchmarks/nft/sms2fr/projection/graphemic.mata}"
if [ ! -f "$IN" ]; then
  echo "input '$IN' not found; set ALB_ROOT or pass the input explicitly" >&2
  exit 1
fi
mkdir -p .tmp
for i in $(seq "$rounds"); do
  for v in base candidate; do
    if [ "$v" = base ]; then bin="$base"; else bin="$cand"; fi
    # the timer runs inside the slot, so waiting for idle CPUs is not measured
    python3 "$ALB_ROOT/scripts/cpu_slots.py" --cpus 6 -- \
      /usr/bin/time -o .tmp/p.time -f "%e" "$bin" --keep=1 --then=reduce "$IN" > /dev/null
    echo "$i $v $(cat .tmp/p.time)" >> .tmp/ab-pairs.txt
  done
done
tail -n $((2 * rounds)) .tmp/ab-pairs.txt
