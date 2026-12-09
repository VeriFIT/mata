#!/bin/bash
# Per-instance interleaved A/B with a per-instance timeout. Output: instance, arm, time or DNF.
MATA_DIR=${MATA_DIR:?set MATA_DIR to the repo checkout to measure}
cd "$MATA_DIR"
ROUNDS=${ROUNDS:-4}
TIMEOUT=${TIMEOUT:-30}
mapfile -t FILES < build/release/g++/tests-integration/inputs/single-automata.input
for round in $(seq 1 $ROUNDS); do
    for f in "${FILES[@]}"; do
        rel=${f#$PWD/}
        rel=${rel#tests-integration/}
        for arm in candidate parent parent-control; do
            case $arm in
                candidate) probe=${PROBE_CAND:?path to the candidate build of tools/probe_one.cc};;
                *) probe=${PROBE_PARENT:?path to the base build of tools/probe_one.cc};;
            esac
            out=$(timeout $TIMEOUT taskset --cpu-list 2 $probe "tests-integration/$rel" 2>/dev/null)
            if [ $? -eq 124 ]; then
                echo "$round $arm $rel DNF"
            else
                t=$(echo "$out" | head -1 | awk '{print $2}')
                echo "$round $arm $rel $t"
            fi
        done
    done
    # Synthetic shapes
    for shape in 60:200:5 5000:40000:10; do
        IFS=: read st tr al <<< "$shape"
        for arm in candidate parent parent-control; do
            case $arm in candidate) probe=${PROBE_SYN_CAND:?path to the candidate build of probe_synthetic};; *) probe=${PROBE_SYN_PARENT:?path to the base build of probe_synthetic};; esac
            out=$(timeout $TIMEOUT taskset --cpu-list 2 $probe $st $tr $al 2>/dev/null)
            if [ $? -eq 124 ]; then echo "$round $arm synth:$shape DNF"; else echo "$round $arm synth:$shape $(echo $out | awk '{print $2}')"; fi
        done
    done
done
