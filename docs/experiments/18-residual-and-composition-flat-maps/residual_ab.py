#!/usr/bin/env python3
"""Full z3-noodler-reduce family: rotated, pinned, median A/B with exact result comparison."""

import concurrent.futures
import json
import math
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
CPUS = [16, 17, 18, 19, 20, 21, 22, 23]


def invoke(variant, job, cpu, budget, timeout=120):
    command = [
        "taskset",
        "--cpu-list",
        str(cpu),
        str(ROOT / f"residual-{variant}"),
        job["mode"],
        str(budget),
        *job["args"],
    ]
    try:
        process = subprocess.run(command, check=False, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout"}
    lines = [line.split() for line in process.stdout.splitlines() if line.startswith("RESULT")]
    if process.returncode or not lines:
        return {
            "status": f"error-{process.returncode}",
            "stderr": process.stderr[-500:],
        }
    fields = lines[0]
    return {
        "status": "ok",
        "shape": fields[1:4],
        "time": float(fields[4]),
        "runs": int(fields[5]),
    }


def work(item):
    index, job = item
    variants = ["mapbase", "candidate", "mapbase2"]
    row = {**job}
    for position, variant in enumerate(variants[index % 3 :] + variants[: index % 3]):
        row[variant] = invoke(variant, job, CPUS[index % len(CPUS)], 0.3)
    if any(row[v]["status"] != "ok" for v in variants) or len({tuple(row[v]["shape"]) for v in variants}) != 1:
        print(f"FAILED {job}: {row}", file=sys.stderr, flush=True)
    return row


def main():
    with (ROOT / "residual-jobs.json").open() as source:
        jobs = json.load(source)
    output = ROOT / "residual-timing.jsonl"
    rows = []
    with (
        output.open("w") as sink,
        concurrent.futures.ThreadPoolExecutor(max_workers=len(CPUS)) as pool,
    ):
        for count, row in enumerate(pool.map(work, enumerate(jobs)), 1):
            sink.write(json.dumps(row) + "\n")
            sink.flush()
            rows.append(row)
            if count % 20 == 0:
                print(f"{count}/{len(jobs)}", flush=True)
    for mode in ["after", "with"]:
        good = [
            row
            for row in rows
            if row["mode"] == mode and all(row[v]["status"] == "ok" for v in ["mapbase", "candidate", "mapbase2"])
        ]
        for variant, control in [("candidate", "mapbase"), ("mapbase2", "mapbase")]:
            ratios = [row[variant]["time"] / row[control]["time"] for row in good]
            geo = math.exp(sum(math.log(ratio) for ratio in ratios) / len(ratios))
            total = sum(row[variant]["time"] for row in good) / sum(row[control]["time"] for row in good)
            print(f"{mode} n={len(good)} {variant}/{control}: geomean {geo:.3f}, sum {total:.3f}")
    print(
        "failures",
        sum(any(row[v]["status"] != "ok" for v in ["mapbase", "candidate", "mapbase2"]) for row in rows),
    )


if __name__ == "__main__":
    main()
