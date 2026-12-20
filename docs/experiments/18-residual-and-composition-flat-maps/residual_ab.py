#!/usr/bin/env python3
"""Rotated, pinned, median A/B/A-control timing of residual reductions with exact result comparison.

usage: residual_ab.py screen <corpus> | time | analyze

<corpus> is nfa-bench's ``benchmarks/nfa/z3-noodler-reduce``. Binaries ``residual-{mapbase,candidate,mapbase2}``
(``residual.cc`` linked against the base, the candidate and the base again) and all outputs are in ``$RESIDUAL_WORK``
(default: the current directory). ``$RESIDUAL_CPUS`` lists the CPUs, one worker per CPU (default: 16-23).
"""

import concurrent.futures
import json
import math
import os
import queue
import subprocess
import sys
from pathlib import Path

WORK = Path(os.environ.get("RESIDUAL_WORK", ".")).resolve()
CPUS = [int(cpu) for cpu in os.environ.get("RESIDUAL_CPUS", "16,17,18,19,20,21,22,23").split(",")]
VARIANTS = ["mapbase", "candidate", "mapbase2"]
MODES = ["after", "with"]
SCREEN_TIMEOUT = 10
JOBS_PATH = WORK / "residual-jobs.json"
TIMING_PATH = WORK / "residual-timing.jsonl"


def invoke(variant, job, cpu, budget, timeout=120):
    command = [
        "taskset",
        "--cpu-list",
        str(cpu),
        str(WORK / f"residual-{variant}"),
        job["mode"],
        str(budget),
    ]
    command += job["args"]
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
        "result": fields[1:5],
        "time": float(fields[5]),
        "runs": int(fields[6]),
    }


def run_pinned(work, jobs):
    """Runs work(index, job, cpu) for every job, with each CPU held by one job at a time."""
    free = queue.Queue()
    for cpu in CPUS:
        free.put(cpu)

    def pinned(item):
        cpu = free.get()
        try:
            return work(*item, cpu)
        finally:
            free.put(cpu)

    with concurrent.futures.ThreadPoolExecutor(max_workers=len(CPUS)) as pool:
        yield from pool.map(pinned, enumerate(jobs))


def screen(corpus):
    """Keeps the inputs on which the base build finishes within SCREEN_TIMEOUT seconds and does not fail."""
    jobs = [{"mode": mode, "args": [str(path)]} for mode in MODES for path in sorted(Path(corpus).rglob("*.mata"))]

    def work(_index, job, cpu):
        return {**job, "screen": invoke("mapbase", job, cpu, 0, SCREEN_TIMEOUT)}

    kept = [
        {"mode": row["mode"], "args": row["args"]} for row in run_pinned(work, jobs) if row["screen"]["status"] == "ok"
    ]
    with JOBS_PATH.open("w") as sink:
        json.dump(kept, sink, indent=1)
    print(f"kept {len(kept)} of {len(jobs)} jobs")


def time_all():
    with JOBS_PATH.open() as source:
        jobs = json.load(source)

    def work(index, job, cpu):
        row = {**job}
        for variant in VARIANTS[index % 3 :] + VARIANTS[: index % 3]:
            row[variant] = invoke(variant, job, cpu, 0.3)
        return row

    with TIMING_PATH.open("w") as sink:
        for count, row in enumerate(run_pinned(work, jobs), 1):
            sink.write(json.dumps(row) + "\n")
            sink.flush()
            if count % 20 == 0:
                print(f"{count}/{len(jobs)}", flush=True)
    analyze()


def analyze():
    """Prints the failures, the jobs whose result differs between builds, and the time ratios of each mode.

    Jobs with different results stay in the ratios: a slower different result is part of the candidate's cost.
    """
    with TIMING_PATH.open() as source:
        rows = [json.loads(line) for line in source]
    failed = [row for row in rows if any(row[v]["status"] != "ok" for v in VARIANTS)]
    timed = [row for row in rows if row not in failed]
    different = [row for row in timed if len({tuple(row[v]["result"]) for v in VARIANTS}) != 1]
    print(f"failures {len(failed)}, different results {len(different)} of {len(timed)} timed jobs")
    for row in different:
        results = {v: row[v]["result"] for v in VARIANTS}
        times = {v: row[v]["time"] for v in VARIANTS}
        print(f"different result: {row['mode']} {row['args'][0]} {results} {times}")
    for mode in MODES:
        good = [row for row in timed if row["mode"] == mode]
        if not good:
            print(f"{mode}: no successful measurements")
            continue
        for variant, control in [("candidate", "mapbase"), ("mapbase2", "mapbase")]:
            ratios = [row[variant]["time"] / row[control]["time"] for row in good]
            geo = math.exp(sum(math.log(ratio) for ratio in ratios) / len(ratios))
            total = sum(row[variant]["time"] for row in good) / sum(row[control]["time"] for row in good)
            print(f"{mode} n={len(good)} {variant}/{control}: geomean {geo:.3f}, sum {total:.3f}")


if __name__ == "__main__":
    command = sys.argv[1] if len(sys.argv) > 1 else ""
    if command == "screen" and len(sys.argv) == 3:
        screen(sys.argv[2])
    elif command == "time":
        time_all()
    elif command == "analyze":
        analyze()
    else:
        raise SystemExit(__doc__)
