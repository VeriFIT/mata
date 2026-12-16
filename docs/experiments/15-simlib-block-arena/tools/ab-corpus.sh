#!/usr/bin/env bash
# usage: ab-corpus.sh <label> <binary> — run the 156-instance reduce corpus with <binary>,
# per instance: wall time + result states/transitions. Writes .tmp/corpus-<label>.tsv
set -e
cd ~/projects/mata/.workspaces/simlib-803
label="$1"
bin="$2"
out=".tmp/corpus-$label.tsv"
echo -e "instance\ttime_s\tstates\ttransitions" > "$out"
for f in ~/projects/automata-lib-bench/.workspaces/nft-ab/benchmarks/nfa-bench/benchmarks/nft/*/reduce/*.mata; do
  name=$(basename "$f")
  if timeout 120 /usr/bin/time -f "%e" "$bin" --keep=1 --then=reduce "$f" > .tmp/c.out 2> .tmp/c.err; then
    st=$(grep -oP 'states: \K[0-9]+' .tmp/c.out | head -1)
    tr=$(grep -oP 'transitions: \K[0-9]+' .tmp/c.out | head -1)
    t=$(head -1 .tmp/c.err)
    echo -e "$name\t$t\t$st\t$tr" >> "$out"
  else
    echo -e "$name\tTO\t\t" >> "$out"
  fi
done
echo "done $label"
