#!/usr/bin/env python3
"""Dump, screen and time the subset-construction variants of tools/harness.cc.

usage: ab.py dump <nfa-bench>/benchmarks/nfa <out-dir> <harness>
       ab.py time <out-dir> <out.json> <variant>=<harness>:<mode> ...

`dump` samples the families as EXP-17 did (seed 1), writes the non-deterministic inputs as flat files and keeps those
on which `<harness> bench` (Mata) finishes in 10 s and takes at least 0.1 ms. `time` runs every variant on every kept
input, pinned to one of the CPUs in CPUS, in an order rotated per input, and stores the median times; every variant
must give the same DFA (checksum). For an A/A control, give a byte copy of a binary as another variant.
"""

import concurrent.futures
import glob
import json
import math
import os
import queue
import random
import statistics
import subprocess
import sys
import threading

FAMILIES = [
    ("automata_inclusion", 272),
    ("email_filter", 75),
    ("z3-noodler-reduce", 137),
    ("bool_comb", 600),
    ("z3-noodler", 1200),
    ("regexps", 800),
    ("presburger-explicit", 174),
    ("ws1s", 265),
]
CPUS = [4, 6, 8, 10, 12, 14]


def result(cmd: list[str], timeout: float, allow_timeout: bool = False) -> list[str] | None:
    try:
        completed = subprocess.run(cmd, check=False, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired as exc:
        if allow_timeout:
            return None
        raise RuntimeError(f"timed out after {timeout}s: {cmd}") from exc
    except OSError as exc:
        raise RuntimeError(f"could not run {cmd}: {exc}") from exc
    if completed.returncode != 0:
        raise RuntimeError(f"{cmd} exited {completed.returncode}: {completed.stderr.strip()}")
    lines = [line.split() for line in completed.stdout.splitlines() if line.startswith("RESULT")]
    if not lines:
        raise RuntimeError(f"{cmd} produced no RESULT: {completed.stderr.strip()}")
    return lines[0]


def dump(corpus: str, out_dir: str, harness: str) -> int:
    random.seed(1)
    files = []
    for family, count in FAMILIES:
        found = sorted(glob.glob(f"{corpus}/{family}/**/*.mata", recursive=True))
        files += [(family, f) for f in random.sample(found, min(count, len(found)))]
    os.makedirs(out_dir, exist_ok=True)

    def one(item: tuple[int, tuple[str, str]]) -> dict | None:
        index, (family, path) = item
        flat = f"{out_dir}/{index:05d}.nfa"
        dumped = result([harness, "dump", path, flat], 30)
        if dumped is None or dumped[1] != "ok":
            return None
        timed = result([harness, "bench", flat, "1", "0"], 10, allow_timeout=True)
        if timed is None or float(timed[4]) < 1e-4:
            if os.path.exists(flat):
                os.remove(flat)
            return None
        return {"family": family, "source": path, "flat": flat}

    with concurrent.futures.ThreadPoolExecutor(16) as pool:
        futures = [pool.submit(one, item) for item in enumerate(files)]
    kept = []
    failures = []
    for (index, (family, path)), future in zip(enumerate(files), futures, strict=True):
        error = future.exception()
        if error is not None:
            flat = f"{out_dir}/{index:05d}.nfa"
            if os.path.exists(flat):
                os.remove(flat)
            failures.append({"family": family, "source": path, "error": str(error)})
        elif (outcome := future.result()) is not None:
            kept.append(outcome)
    with open(f"{out_dir}/inputs.json", "w") as f:
        json.dump({"inputs": kept, "failures": failures} if failures else kept, f, indent=1)
    for failure in failures:
        print(f"dump failed: {failure['source']}: {failure['error']}", file=sys.stderr)
    if failures:
        return 1
    print(len(files), "sampled,", len(kept), "kept")
    return 0


def time(out_dir: str, out_json: str, variants: list[str]) -> int:
    with open(f"{out_dir}/inputs.json") as f:
        inputs = json.load(f)
    parsed = [(name, *spec.split(":")) for name, spec in (v.split("=", 1) for v in variants)]
    work: queue.Queue = queue.Queue()
    for index, item in enumerate(inputs):
        work.put((index, item))
    rows = []
    failures = []

    def worker(cpu: int) -> None:
        while True:
            try:
                index, item = work.get_nowait()
            except queue.Empty:
                return
            try:
                shift = index % len(parsed)
                times, sums = {}, set()
                for name, binary, mode in parsed[shift:] + parsed[:shift]:
                    cmd = [
                        "taskset",
                        "-c",
                        str(cpu),
                        binary,
                        mode,
                        item["flat"],
                        "200",
                        "0.3",
                    ]
                    fields = result(cmd, 120)
                    times[name] = float(fields[5])
                    sums.add((fields[1], fields[2], fields[3]))
                if len(sums) != 1:
                    raise RuntimeError(f"DFA differs: {item['source']}")
                rows.append({"family": item["family"], **times})
            except Exception as exc:
                failures.append({"source": item["source"], "error": str(exc)})
                print(f"timing failed: {item['source']}: {exc}", file=sys.stderr)
                raise

    threads = [threading.Thread(target=worker, args=(cpu,)) for cpu in CPUS]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    with open(out_json, "w") as f:
        json.dump({"rows": rows, "failures": failures} if failures else rows, f, indent=1)
    if failures:
        return 1
    base = parsed[0][0]
    for name, _, _ in parsed[1:]:
        ratios = [row[name] / row[base] for row in rows]
        geomean = math.exp(sum(map(math.log, ratios)) / len(ratios))
        total = sum(row[name] for row in rows) / sum(row[base] for row in rows)
        print(f"{name}/{base}: geomean {geomean:.3f} median {statistics.median(ratios):.3f} sum {total:.3f}")
    return 0


if __name__ == "__main__":
    if sys.argv[1] == "dump":
        raise SystemExit(dump(*sys.argv[2:5]))
    raise SystemExit(time(sys.argv[2], sys.argv[3], sys.argv[4:]))
