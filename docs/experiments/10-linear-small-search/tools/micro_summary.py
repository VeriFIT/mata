#!/usr/bin/env python3
"""Summarise several runs of micro.cc: per element type, mode, key pattern and size, the ratios of the two linear
scans to std::lower_bound, as the median over the runs (and over the hit rates of the uniform pattern), with the range
over the runs in parentheses. Pattern 'uniform' pools the 100/50/0% hit rates; 'end' is micro.cc's end pattern.
Columns: 'std ns' is std::lower_bound's time per query, 'exit' the early-exit scan and 'count' the branch-free scan,
both relative to std::lower_bound. The trailing order and *_ns columns record the execution protocol and individual
repetitions; this summary uses only the first nine columns.

usage: micro_summary.py <micro output>...
"""

import collections
import statistics
import sys


def main(paths):
    if not paths:
        sys.exit(__doc__)
    # (element, mode, pattern, n) -> run -> list of (exit/, count/) over the hit rates
    ratios = collections.defaultdict(lambda: collections.defaultdict(list))
    std_ns = collections.defaultdict(list)
    for run, path in enumerate(paths):
        with open(path) as file:
            lines = file.read().splitlines()
        if not lines or not lines[0].startswith("element"):
            sys.exit(f"{path}: not an output of micro.cc")
        for line in lines[1:]:
            # Fields after the nine summary columns record the execution order and individual repetitions.
            element, mode, n, hit, std, _exit, _count, exit_ratio, count_ratio = line.split()[:9]
            key = (element, mode, "end" if hit == "end" else "uniform", int(n))
            ratios[key][run].append((float(exit_ratio), float(count_ratio)))
            std_ns[key].append(float(std))
    print("| element | mode | keys | n | std ns | exit | count |")
    print("| --- | --- | --- | ---: | ---: | ---: | ---: |")
    for key in sorted(ratios):
        cells = []
        for column in (0, 1):
            per_run = [statistics.median(r[column] for r in runs) for runs in ratios[key].values()]
            cells.append(f"{statistics.median(per_run):.2f} ({min(per_run):.2f}–{max(per_run):.2f})")
        element, mode, pattern, n = key
        print(
            f"| {element} | {mode} | {pattern} | {n} | {statistics.median(std_ns[key]):.1f} | {cells[0]} | {cells[1]} |"
        )


if __name__ == "__main__":
    main(sys.argv[1:])
