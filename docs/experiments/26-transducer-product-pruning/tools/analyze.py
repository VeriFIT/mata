#!/usr/bin/env python3
"""Compares every solver of a table of solver.py with the solver `base`.

usage: analyze.py [--files] TABLE.tsv
"""

import collections
import csv
import sys

SOLVED = ("sat", "unsat")


def summarize(label, pairs):
    both = [(b, c) for b, c in pairs if b["answer"] in SOLVED and c["answer"] in SOLVED]
    solved = [sum(row["answer"] in SOLVED for row in side) for side in zip(*pairs)]
    checks = [sum(int(row["final_checks"]) for row in side) for side in zip(*pairs)]
    print(f"{label}: {len(pairs)} runs, solved {solved[0]} -> {solved[1]}, final checks {checks[0]} -> {checks[1]}")
    if not both:
        return
    giga = [sum(int(row["instructions"]) for row in side) / 1e9 for side in zip(*both)]
    cpu = [sum(float(row["cpu_seconds"]) for row in side) for side in zip(*both)]
    print(
        f"  solved by both: {len(both)}, instructions {giga[0]:.0f} -> {giga[1]:.0f} G ({giga[1] / giga[0]:.3f}), "
        f"CPU time {cpu[0]:.0f} -> {cpu[1]:.0f} s ({cpu[1] / cpu[0]:.3f}), "
        f"other search {sum(b['search'] != c['search'] for b, c in both)}, "
        f"other answer {sum(b['answer'] != c['answer'] for b, c in both)}"
    )


def main():
    arguments = [argument for argument in sys.argv[1:] if argument != "--files"]
    if len(arguments) != 1:
        sys.exit(__doc__)
    solvers = collections.defaultdict(dict)
    with open(arguments[0], encoding="utf-8", newline="") as table:
        for row in csv.DictReader(table, delimiter="\t"):
            solvers[row["solver"]][row["file"], row["seed"]] = row
    base = solvers.pop("base", None)
    if not base or not solvers:
        sys.exit("the table needs the solver base and another one")
    for name, runs in solvers.items():
        if runs.keys() != base.keys():
            sys.exit(f"{name} and base have different runs")
        summarize(name, [(base[key], runs[key]) for key in base])
        if "--files" in sys.argv:
            for path in sorted({path for path, _ in base}):
                summarize(f"  {path}", [(base[key], runs[key]) for key in base if key[0] == path])


if __name__ == "__main__":
    main()
