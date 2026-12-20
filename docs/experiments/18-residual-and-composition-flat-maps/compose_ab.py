#!/usr/bin/env python3
"""Full-corpus, rotated A/B/A-control timing for the two NFT composition jump modes.

usage: compose_ab.py discover|screen [all|length|timeouts]|time|analyze

Environment: ``$COMPOSE_CORPUS`` is nfa-bench's ``benchmarks/nft``; ``$COMPOSE_TRMORPH`` is a ``trmorph`` directory
with ``composition/`` (optional); ``$COMPOSE_WORK`` holds the ``ops-<variant>`` binaries (``ops.cc`` linked against
each libmata build) and all outputs (default: the current directory); ``$COMPOSE_CPUS`` lists the CPUs, one worker per
CPU.
"""

import concurrent.futures
import json
import math
import os
import queue
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(os.environ.get("COMPOSE_WORK", ".")).resolve()
CORPUS = Path(os.environ.get("COMPOSE_CORPUS", "benchmarks/nft")).resolve()
TRMORPH = Path(os.environ["COMPOSE_TRMORPH"]).resolve() if "COMPOSE_TRMORPH" in os.environ else None
CPUS = [int(cpu) for cpu in os.environ.get("COMPOSE_CPUS", "0,2,5,8,10,12,13,14").split(",")]
VARIANT_NAMES = os.environ.get("COMPOSE_VARIANTS", "base,candidate,control").split(",")
VARIANTS = [(name, str(ROOT / f"ops-{name}")) for name in VARIANT_NAMES]
TIMING_PATH = ROOT / os.environ.get("COMPOSE_TIMING", "timing.jsonl")
ANALYSIS_PATH = ROOT / os.environ.get("COMPOSE_ANALYSIS", "analysis.json")


def metadata(path):
    path = Path(path)
    family = path.relative_to(CORPUS).parts[0] if path.is_relative_to(CORPUS) else "trmorph"
    parts = path.parts
    kind = parts[parts.index("composition") + 1]
    return family, kind


def invoke(binary, job, reps, budget, cpu, timeout):
    cmd = [
        "taskset",
        "--cpu-list",
        str(cpu),
        binary,
        job["mode"],
        str(reps),
        str(budget),
        job["path"],
    ]
    started = time.monotonic()
    try:
        proc = subprocess.run(cmd, check=False, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "elapsed": time.monotonic() - started}
    lines = [line.split() for line in proc.stdout.splitlines() if line.startswith("RESULT")]
    if proc.returncode or not lines:
        return {
            "status": f"error-{proc.returncode}",
            "elapsed": time.monotonic() - started,
            "stderr": proc.stderr[-500:],
        }
    fields = lines[0]
    return {
        "status": "ok",
        "elapsed": time.monotonic() - started,
        "size": int(fields[1]),
        "checksum": fields[2],
        "min": float(fields[3]),
        "median": float(fields[4]),
        "runs": int(fields[5]),
    }


def execute(jobs, work, output):
    """Runs work(index, job, cpu) for every job, with each CPU held by one job at a time."""
    free = queue.Queue()
    for cpu in CPUS:
        free.put(cpu)

    def pinned(index, job):
        cpu = free.get()
        try:
            return work(index, job, cpu)
        finally:
            free.put(cpu)

    with (
        open(output, "w") as sink,
        concurrent.futures.ThreadPoolExecutor(max_workers=len(CPUS)) as pool,
    ):
        futures = [pool.submit(pinned, index, job) for index, job in enumerate(jobs)]
        for completed, future in enumerate(concurrent.futures.as_completed(futures), 1):
            row = future.result()
            sink.write(json.dumps(row) + "\n")
            sink.flush()
            if completed % 250 == 0:
                print(f"{output.name}: {completed}/{len(jobs)}", flush=True)


def discover():
    paths = sorted(CORPUS.glob("**/composition/**/*.mata"))
    trmorph = sorted(TRMORPH.glob("composition/**/*.mata")) if TRMORPH else []
    jobs = []
    for path in paths + trmorph:
        family, kind = metadata(path)
        if kind == "length_formula":
            sync = "00" if "sync_0_0" in path.parts else "10"
            modes = (f"compose_lf_{sync}", f"compose_lf_{sync}_nj")
        else:
            modes = ("compose", "compose_nj")
        for mode in modes:
            jobs.append({"path": str(path), "mode": mode, "family": family, "kind": kind})
    with open(ROOT / "inputs.json", "w") as sink:
        json.dump(jobs, sink, indent=2)
    print(f"{len(paths)} main files + {len(trmorph)} trmorph files; {len(jobs)} mode jobs")


def screen(selection="all"):
    """Screens every job on the first variant; ``timeouts`` re-screens the timed-out ones with a longer limit."""
    with open(ROOT / "inputs.json") as source:
        jobs = json.load(source)
    output = ROOT / "screen.jsonl"
    if selection == "timeouts":
        timed_out = {key for key, status in load_screen().items() if status == "timeout"}
        jobs = [job for job in jobs if (job["path"], job["mode"]) in timed_out]
        output = ROOT / "screen-timeouts.jsonl"
    elif selection != "all":
        raise ValueError(selection)

    def work(index, job, cpu):
        timeout = 300 if job["family"] == "trmorph" or selection == "timeouts" else 60
        result = invoke(VARIANTS[0][1], job, 1, 0, cpu, timeout)
        return {**job, "screen": result}

    execute(jobs, work, output)


def load_screen():
    """Screen status of each (path, mode), with the re-screen of the timed-out jobs taking precedence."""
    statuses = {}
    for name in ("screen.jsonl", "screen-timeouts.jsonl"):
        if (ROOT / name).exists():
            with open(ROOT / name) as source:
                for line in source:
                    row = json.loads(line)
                    statuses[(row["path"], row["mode"])] = row["screen"]["status"]
    return statuses


def time_all():
    with open(ROOT / "inputs.json") as source:
        statuses = load_screen()
        jobs = [job for job in json.load(source) if statuses.get((job["path"], job["mode"])) == "ok"]
    jobs.sort(key=lambda job: (job["path"], job["mode"]))

    def work(index, job, cpu):
        row = dict(job)
        semantic = set()
        timeout = 600 if job["family"] == "trmorph" else 120
        for name, binary in VARIANTS[index % len(VARIANTS) :] + VARIANTS[: index % len(VARIANTS)]:
            result = invoke(binary, job, 40, 0.10, cpu, timeout)
            row[name] = result
            if result["status"] == "ok":
                semantic.add((result["size"], result["checksum"]))
            else:
                return row
        row["semantic_match"] = len(semantic) == 1
        return row

    execute(jobs, work, TIMING_PATH)


def ratios(rows, variant, base, metric):
    return [
        row[variant][metric] / row[base][metric] for row in rows if row[base][metric] > 0 and row[variant][metric] > 0
    ]


def summary(rows, metric):
    result = {}
    candidates = [name for name in VARIANT_NAMES if name not in ("base", "control")]
    for variant in candidates + ["control"]:
        values = ratios(rows, variant, "base", metric)
        result[variant] = {
            "geomean": math.exp(statistics.fmean(map(math.log, values))),
            "sum": sum(row[variant][metric] for row in rows) / sum(row["base"][metric] for row in rows),
            "median": statistics.median(values),
        }
    for variant in candidates:
        values = ratios(rows, variant, "control", metric)
        result[f"{variant}_over_control"] = {
            "geomean": math.exp(statistics.fmean(map(math.log, values))),
            "sum": sum(row[variant][metric] for row in rows) / sum(row["control"][metric] for row in rows),
            "median": statistics.median(values),
        }
    return result


def analyze():
    with open(TIMING_PATH) as source:
        rows = [json.loads(line) for line in source]
    complete = [row for row in rows if row.get("semantic_match")]
    bad = [row for row in rows if not row.get("semantic_match")]
    print(f"rows={len(rows)} complete_semantic_match={len(complete)} unavailable_or_mismatch={len(bad)}")
    groups = [("ALL", complete)]
    groups += [(mode, [r for r in complete if r["mode"] == mode]) for mode in sorted({r["mode"] for r in complete})]
    groups += [
        (
            f"{family}/{kind}",
            [r for r in complete if (r["family"], r["kind"]) == (family, kind)],
        )
        for family, kind in sorted({(r["family"], r["kind"]) for r in complete})
    ]
    groups += [
        (
            f"{family}/{kind}/{mode}",
            [r for r in complete if (r["family"], r["kind"], r["mode"]) == (family, kind, mode)],
        )
        for family, kind, mode in sorted({(r["family"], r["kind"], r["mode"]) for r in complete})
    ]
    report = {}
    for label, group in groups:
        if not group:
            continue
        report[label] = {
            "n": len(group),
            "median": summary(group, "median"),
            "min": summary(group, "min"),
        }
        print(label, json.dumps(report[label], sort_keys=True))
    candidate = next(name for name in VARIANT_NAMES if name not in ("base", "control"))
    print(f"Worst {candidate}/base median ratios (with control/base):")
    worst = sorted(
        complete,
        key=lambda r: r[candidate]["median"] / r["base"]["median"],
        reverse=True,
    )[:20]
    for row in worst:
        print(
            f"{row[candidate]['median'] / row['base']['median']:.3f} "
            f"control={row['control']['median'] / row['base']['median']:.3f} "
            f"{row['mode']} {row['path']}"
        )
    with open(ANALYSIS_PATH, "w") as sink:
        json.dump({"summary": report, "bad_rows": bad}, sink, indent=2)


if __name__ == "__main__":
    command = sys.argv[1] if len(sys.argv) > 1 else ""
    if command == "discover":
        discover()
    elif command == "screen":
        screen(sys.argv[2] if len(sys.argv) > 2 else "all")
    elif command == "time":
        time_all()
    elif command == "analyze":
        analyze()
    else:
        raise SystemExit("usage: compose_ab.py discover|screen|time|analyze")
