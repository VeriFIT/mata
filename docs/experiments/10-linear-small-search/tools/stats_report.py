#!/usr/bin/env python3
"""Summarise the MATA_SEARCH_STATS histograms written by sample.py stats.

usage: stats_report.py <experiment>.txt...

Each input line is 'site bucket calls sum_of_positions'; buckets 0..64 are exact range sizes, bucket 65 + k holds
sizes in (64 * 2^k, 128 * 2^k]. Per experiment and site, prints the calls, the share of calls on ranges of at most
4/8/16/32 elements, the median size, and the mean position of the result relative to the size over the calls on
2 to 64 elements (0: the first element, 1: past the last one; a forward scan with an early exit does about that
share of the range).
"""

import pathlib
import sys

SITES = [
    "set_find",
    "set_insert",
    "post_find",
    "post_insert",
    "small_find",
    "small_insert",
    "small_merge",
]
LIMITS = [4, 8, 16, 32]


def size_label(bucket):
    if bucket <= 64:
        return str(bucket)
    # Bucket 79 also holds every larger range clamped by SearchStats::bucket().
    return ">1048576" if bucket == 79 else f"<={64 << (bucket - 64)}"


def main(paths):
    if not paths:
        sys.exit(__doc__)
    totals = {}
    print("| experiment | site | calls | " + " | ".join(f"<= {n}" for n in LIMITS) + " | median n | position |")
    print("| --- | --- | ---: | " + " | ".join("---:" for _ in LIMITS) + " | ---: | ---: |")
    for path in paths:
        name = pathlib.Path(path).stem
        hist = {}
        positions = {}
        for line in pathlib.Path(path).read_text().splitlines():
            site, bucket, calls, position_sum = (int(f) for f in line.split())
            hist.setdefault(site, {}).setdefault(bucket, 0)
            hist[site][bucket] += calls
            if 2 <= bucket <= 64:
                relative = positions.setdefault(site, [0, 0.0])
                relative[0] += calls
                relative[1] += position_sum / bucket
        for site, buckets in sorted(hist.items()):
            calls = sum(buckets.values())
            totals[site] = totals.get(site, 0) + calls
            shares = [sum(c for b, c in buckets.items() if b <= n) / calls for n in LIMITS]
            running, median = 0, None
            for bucket in sorted(buckets):
                running += buckets[bucket]
                if running * 2 >= calls:
                    median = size_label(bucket)
                    break
            counted, relative_sum = positions.get(site, (0, 0.0))
            position = f"{relative_sum / counted:.2f}" if counted else "–"
            print(
                f"| {name} | {SITES[site]} | {calls:,} | "
                + " | ".join(f"{100 * s:.1f}%" for s in shares)
                + f" | {median} | {position} |"
            )
    print()
    print("| site | calls, all experiments |")
    print("| --- | ---: |")
    for site, calls in sorted(totals.items()):
        print(f"| {SITES[site]} | {calls:,} |")


if __name__ == "__main__":
    main(sys.argv[1:])
