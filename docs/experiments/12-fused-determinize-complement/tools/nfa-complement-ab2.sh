#!/bin/bash
# Per-instance interleaved A/B with a per-instance timeout. Output: round, arm, instance, time, DNF (timeout) or
#  FAIL (probe error, non-'ok' output).
MATA_DIR=${MATA_DIR:?set MATA_DIR to the repo checkout to measure}
cd "$MATA_DIR" || exit 1
ROUNDS=${ROUNDS:-4}
TIMEOUT=${TIMEOUT:-30}
# The corpus list in the source tree; the build only substitutes its directory placeholder.
mapfile -t FILES < <(sed 's|^@CMAKE_CURRENT_SOURCE_DIR@/||' tests-integration/inputs/single-automata.input.in)

# Print one result line for the probe invocation "$@" labelled with round $1, arm $2 and instance $3.
run() {
    local round=$1 arm=$2 instance=$3 out status verdict seconds
    shift 3
    out=$(timeout "$TIMEOUT" taskset --cpu-list 2 "$@" 2>/dev/null)
    status=$?
    read -r verdict seconds _ <<< "$out"
    if [ "$status" -eq 124 ]; then
        echo "$round $arm $instance DNF"
    elif [ "$status" -ne 0 ] || [ "$verdict" != ok ] || [ -z "$seconds" ]; then
        echo "$round $arm $instance FAIL"
    else
        echo "$round $arm $instance $seconds"
    fi
}

for round in $(seq 1 "$ROUNDS"); do
    for rel in "${FILES[@]}"; do
        for arm in candidate parent parent-control; do
            case $arm in
                candidate) probe=${PROBE_CAND:?path to the candidate build of tools/probe_one.cc};;
                *) probe=${PROBE_PARENT:?path to the base build of tools/probe_one.cc};;
            esac
            run "$round" "$arm" "$rel" "$probe" "tests-integration/$rel"
        done
    done
    # Synthetic shapes: states:transitions:symbols.
    for shape in 60:200:5 5000:40000:10; do
        IFS=: read -r st tr al <<< "$shape"
        for arm in candidate parent parent-control; do
            case $arm in
                candidate) probe=${PROBE_SYN_CAND:?path to the candidate build of tools/probe_synthetic.cc};;
                *) probe=${PROBE_SYN_PARENT:?path to the base build of tools/probe_synthetic.cc};;
            esac
            run "$round" "$arm" "synth:$shape" "$probe" "$st" "$tr" "$al"
        done
    done
done
