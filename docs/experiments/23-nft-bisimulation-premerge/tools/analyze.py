#!/usr/bin/env python3
"""Candidate/base ratios of ab.py runs: total, geometric mean, timeouts, differing results and the largest movers.

usage: analyze.py [--min-seconds S] <out-dir>...
Per input and binary, the fastest of the runs counts; an input counts once both binaries finished it in every run.
With --min-seconds, only inputs whose base takes at least S seconds count.
"""

import argparse
import math
import pathlib


def load(path: pathlib.Path) -> tuple[dict[str, tuple[float, str]], set[str]]:
    times, failed = {}, set()
    for line in path.read_text().splitlines():
        fields = line.split("\t")
        if fields[1] in ("TIMEOUT", "ERROR"):
            failed.add(fields[0])
        else:
            times[fields[0]] = (float(fields[1]), "\t".join(fields[2:5]))
    return times, failed


def fastest(dirs: list[pathlib.Path], binary: str) -> tuple[dict[str, tuple[float, set[str]]], set[str]]:
    """Per input: the fastest time and the set of result fingerprints over all runs; the inputs that failed in, or are
    missing from, any run."""
    best: dict[str, tuple[float, set[str]]] = {}
    finished: dict[str, int] = {}
    failed: set[str] = set()
    for directory in dirs:
        times, run_failed = load(directory / f"{binary}.tsv")
        failed |= run_failed
        for path, (seconds, result) in times.items():
            previous = best.get(path, (math.inf, set()))
            best[path] = (min(previous[0], seconds), previous[1] | {result})
            finished[path] = finished.get(path, 0) + 1
    failed |= {path for path, count in finished.items() if count != len(dirs)}
    return best, failed


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--min-seconds", type=float, default=0.0)
    parser.add_argument("dirs", nargs="+", type=pathlib.Path)
    args = parser.parse_args()
    base, base_failed = fastest(args.dirs, "base")
    candidate, candidate_failed = fastest(args.dirs, "candidate")
    keys = sorted(
        k
        for k in base.keys() & candidate.keys()
        if k not in base_failed | candidate_failed and base[k][0] >= args.min_seconds
    )
    print(f"inputs {len(keys)}, failed base {len(base_failed)} candidate {len(candidate_failed)}")
    if not keys:
        return
    different = [k for k in keys if base[k][1] != candidate[k][1] or len(base[k][1]) != 1]
    total = sum(candidate[k][0] for k in keys) / sum(base[k][0] for k in keys)
    geomean = math.exp(sum(math.log(candidate[k][0] / base[k][0]) for k in keys) / len(keys))
    print(f"total {total:.3f} geomean {geomean:.3f} different results {len(different)}")
    movers = sorted(keys, key=lambda k: candidate[k][0] / base[k][0])
    for k in movers[:3] + movers[-3:]:
        print(
            f"  {candidate[k][0] / base[k][0]:.3f} {base[k][0]:.4f} -> {candidate[k][0]:.4f} s {pathlib.Path(k).name}"
        )


if __name__ == "__main__":
    main()
