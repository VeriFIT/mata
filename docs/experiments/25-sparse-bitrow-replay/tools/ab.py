#!/usr/bin/env python3
"""Compare replay binaries on one pinned CPU.

usage: ab.py CORPUS REPEATS ROUNDS NAME=BINARY...

The first binary is the base; pass a copy of it under another name as the noise control. The order of the binaries is
reversed in every other round. An input is scored by its best time over the rounds.
"""

import os
import statistics
import subprocess
import sys


def main():
    if len(sys.argv) < 6:
        raise SystemExit(__doc__)
    corpus, repeats, rounds = sys.argv[1], sys.argv[2], int(sys.argv[3])
    binaries = dict(argument.split("=", 1) for argument in sys.argv[4:])
    cpu = int(os.environ.get("ALB_CPUS", "").split(",")[0] or min(os.sched_getaffinity(0)))
    os.sched_setaffinity(0, {cpu})

    best = {name: {} for name in binaries}
    checksums = {name: {} for name in binaries}
    mapping = {}
    for round_index in range(rounds):
        for name in list(binaries)[:: -1 if round_index % 2 else 1]:
            output = subprocess.run(
                [binaries[name], corpus, repeats], check=True, stdout=subprocess.PIPE, text=True
            ).stdout
            for line in output.splitlines():
                fields = line.split("\t")
                if fields[4] != "1":  # Reduced by the simulation engine, not by the bit rows.
                    continue
                key = fields[0]
                best[name][key] = min(best[name].get(key, float("inf")), float(fields[5]))
                checksums[name][key] = fields[7]
                mapping[key] = fields[8]

    base, *others = binaries
    for rows in ("dense", "rank"):
        keys = [key for key in best[base] if mapping[key] == rows]
        if not keys:
            print(f"{rows}: no inputs")
            continue
        for name in others:
            ratios = [best[name][key] / best[base][key] for key in keys]
            mismatches = sum(checksums[name][key] != checksums[base][key] for key in keys)
            totals = [sum(best[variant][key] for key in keys) for variant in (base, name)]
            print(
                f"{rows} n={len(keys)} {name}: mismatches {mismatches} geomean {statistics.geometric_mean(ratios):.4f} "
                f"median {statistics.median(ratios):.4f} total {totals[0]:.6f} -> {totals[1]:.6f} s "
                f"({totals[1] / totals[0]:.4f})"
            )


if __name__ == "__main__":
    main()
