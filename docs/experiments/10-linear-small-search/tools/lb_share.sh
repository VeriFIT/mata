#!/usr/bin/env bash
# Share of samples (%) whose innermost inlined frame is a binary search of libstdc++: std::__lower_bound (every
#  std::lower_bound inlines to it) and the std::ranges binary searches (lower_bound, upper_bound, equal_range,
#  binary_search). The line ranges are those of GCC 16.2's headers; set LB_LINES and RANGES_LINES for another one.
# usage: lb_share.sh <experiment>.data...   (the files written by sample.py perf or nft_sample.py perf)
set -euo pipefail
P=${PERF:-perf}
lb=${LB_LINES:-1502-1525}         # stl_algobase.h: std::__lower_bound
ranges=${RANGES_LINES:-3001-3194} # ranges_algo.h: __lower_bound_fn .. binary_search
[ $# -gt 0 ] || {
    echo "usage: $0 <experiment>.data..." >&2
    exit 2
}
printf '| experiment | samples | std::lower_bound %% | ranges binary searches %% |\n| --- | ---: | ---: | ---: |\n'
for data in "$@"; do
    name=$(basename "$data" .data)
    # Report first: a missing perf or an unreadable profile must fail, not print a row of zeros.
    report=$("$P" report --input "$data" --no-children --sort srcline --stdio 2>/dev/null) || {
        echo "error: perf report failed for $data" >&2
        exit 1
    }
    printf '%s\n' "$report" |
        awk -v n="$name" -v lb="$lb" -v ranges="$ranges" '
            BEGIN { split(lb, l, "-"); split(ranges, r, "-") }
            /^# Samples:/ { samples = $3 }
            /^ *[0-9.]+%/ {
                pct = $1; sub("%", "", pct)
                split($2, loc, ":"); line = loc[2] + 0
                if (loc[1] == "stl_algobase.h" && line >= l[1] && line <= l[2]) std += pct
                else if (loc[1] == "ranges_algo.h" && line >= r[1] && line <= r[2]) rng += pct
            }
            END { printf "| %s | %s | %.2f | %.2f |\n", n, samples, std, rng }'
done
