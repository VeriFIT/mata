#!/usr/bin/env python3
"""Screen, time and analyze the rejected compose_chain(..., Auto) variants of EXP-19.

Subcommands:
  screen   Write the input lists to $CHAIN_WORK/lists/<sample>.list: from a seeded random sample of the .mata files in
           any */composition/<family>/ directory of $CHAIN_CORPUS (benchmarks/nft of nfa-bench), the files that
           $CHAIN_WORK/bin/base finishes within $CHAIN_SCREEN_LIMIT seconds (default 2).
  time     Run every binary of $CHAIN_WORK/bin/ (chain-timing built per variant by build.sh, plus base and control,
           an identical copy of base) on every listed file, one process per file and binary with a limit of
           $CHAIN_FILE_LIMIT seconds (default 20). Binaries are interleaved per file, in an order rotated per file.
           Writes $CHAIN_WORK/out/<sample>.<binary>.<round>.tsv from scratch; a file over the limit, or one the
           harness fails on (e.g. out of memory), gets a TIMEOUT row.
  analyze  Per sample and binary: ratios to base of the total and the geomean, median and p90 of per-file ratios,
           over files both finished. Timeouts are counted. Files whose emptiness answer differs from base are counted
           and left out of the ratios; files whose state count differs are counted and stay in (minimizing other
           operands may change the size of an equivalent result).

Run `screen` and `time` on one CPU of its own, e.g. under automata-lib-bench's scripts/cpu_slots.py, which exports
ALB_CPUS. Environment: CHAIN_CORPUS, CHAIN_WORK, CHAIN_CPU (one CPU to pin to; default $ALB_CPUS),
CHAIN_ROUNDS (default 2).
"""

import collections
import math
import os
import pathlib
import random
import shutil
import statistics
import subprocess
import sys

# Sample name: (family directory under */composition/, number of candidate files drawn).
SAMPLES = {
    "pair": ("pair", 400),
    "replace": ("construct_replace", 400),
    "noodlify": ("transducer_product", 200),
    "sequence": ("sequence", 120),
}


def work() -> pathlib.Path:
    return pathlib.Path(os.environ["CHAIN_WORK"])


def run(binary: pathlib.Path, path: str, limit: float) -> str | None:
    """One harness row for one file, or None when the file exceeds the limit or the harness fails."""
    cpu = os.environ.get("CHAIN_CPU") or os.environ["ALB_CPUS"]
    try:
        result = subprocess.run(
            ["taskset", "--cpu-list", cpu, str(binary), "/dev/stdin"],
            input=f"{path}\n",
            capture_output=True,
            text=True,
            timeout=limit,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return None
    return result.stdout if result.returncode == 0 and result.stdout else None


def screen() -> None:
    corpus = pathlib.Path(os.environ["CHAIN_CORPUS"])
    limit = float(os.environ.get("CHAIN_SCREEN_LIMIT", "2"))
    (work() / "lists").mkdir(parents=True, exist_ok=True)
    for sample, (directory, size) in SAMPLES.items():
        files = sorted(str(p) for p in corpus.glob(f"**/composition/{directory}/*.mata"))
        drawn = sorted(random.Random(19).sample(files, min(size, len(files))))
        kept = [path for path in drawn if run(work() / "bin" / "base", path, limit) is not None]
        (work() / "lists" / f"{sample}.list").write_text("".join(f"{path}\n" for path in kept))
        print(f"{sample}: {len(kept)} kept of {len(drawn)} drawn from {len(files)} files")


def time_all() -> None:
    rounds = int(os.environ.get("CHAIN_ROUNDS", "2"))
    limit = float(os.environ.get("CHAIN_FILE_LIMIT", "20"))
    binaries = sorted((work() / "bin").iterdir())
    out = work() / "out"
    if out.exists():
        shutil.rmtree(out)
    out.mkdir()
    for round_ in range(1, rounds + 1):
        for sample in SAMPLES:
            files = (work() / "lists" / f"{sample}.list").read_text().split()
            for index, path in enumerate(files):
                shift = (index + round_) % len(binaries)
                for binary in binaries[shift:] + binaries[:shift]:
                    row = run(binary, path, limit)
                    with (work() / "out" / f"{sample}.{binary.name}.{round_}.tsv").open("a") as output:
                        output.write(row or f"{path}\tTIMEOUT\n")


def load(sample: str) -> tuple[dict, dict]:
    """Per binary: the best (seconds, states, empty) per file, and the set of files that timed out in some round."""
    best: dict = collections.defaultdict(dict)
    timeouts: dict = collections.defaultdict(set)
    for path in (work() / "out").glob(f"{sample}.*.tsv"):
        binary = path.name.split(".")[1]
        with path.open() as rows:
            for row in rows:
                fields = row.rstrip("\n").split("\t")
                if fields[1] == "TIMEOUT":
                    timeouts[binary].add(fields[0])
                    continue
                previous = best[binary].get(fields[0])
                if previous is None or float(fields[1]) < previous[0]:
                    best[binary][fields[0]] = (
                        float(fields[1]),
                        int(fields[2]),
                        fields[4],
                    )
    return best, timeouts


def analyze() -> None:
    for sample in SAMPLES:
        best, timeouts = load(sample)
        if "base" not in best:
            continue
        for binary in sorted(best.keys() | timeouts.keys()):
            if binary == "base":
                continue
            names = (set(best["base"]) - timeouts["base"]) & (set(best[binary]) - timeouts[binary])
            answers = {n for n in names if best["base"][n][2] != best[binary][n][2]}
            sizes = sum(best["base"][n][1] != best[binary][n][1] for n in names - answers)
            kept = sorted(names - answers)
            ratios = [best[binary][n][0] / best["base"][n][0] for n in kept if best["base"][n][0] > 0]
            summary = f"{sample:9} {binary:32} timeouts {len(timeouts[binary]):3} (base {len(timeouts['base'])})"
            if not ratios:
                print(f"{summary} no files finished by both")
                continue
            total = sum(best[binary][n][0] for n in kept) / sum(best["base"][n][0] for n in kept)
            print(
                f"{summary} files {len(kept):4} total {total:.3f} "
                f"geomean {math.exp(statistics.fmean(map(math.log, ratios))):.3f} "
                f"median {statistics.median(ratios):.3f} p90 {sorted(ratios)[9 * len(ratios) // 10]:.3f} "
                f"answer-mismatches {len(answers)} size-changes {sizes}"
            )


if __name__ == "__main__":
    {"screen": screen, "time": time_all, "analyze": analyze}[sys.argv[1]]()
