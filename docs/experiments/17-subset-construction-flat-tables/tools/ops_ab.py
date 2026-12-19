#!/usr/bin/env python3
"""Screen and time the subset constructions of tools/ops.cc (the InternTable follow-up of EXP-17).

usage: ops_ab.py <flat-dir> <nfa-bench>/benchmarks <out.json> <variant>=<ops binary> ...

<flat-dir> is the output of `ab.py dump`. Samples (seed 7; composition seed 11) 200 of its inputs for `det`,
`intv_det`, `compl_word` and `intv_word`, 200 automata_inclusion pairs for
`lang_diff`, 400 single-NFT files for `nft_det` and `nft_compl`, 500 composition files for `compose` and
`compose_nj`, and 32 random tree automata for `ta_det`. Keeps the jobs on which the first variant finishes in 10 s
and takes at least 20 us (50 us for composition), then times every variant on each, pinned, in an order rotated per
job (median of up to 100 runs within 0.3 s); every variant must give the same result checksum.
"""

import glob
import json
import math
import os
import queue
import random
import subprocess
import sys
import threading

CPUS = [0, 2, 5, 8, 10, 12, 13, 14, 15, 20, 21, 27, 28, 29, 30, 31]


def run(
    binary: str,
    mode: str,
    args: list[str],
    reps: int,
    budget: float,
    cpu: int,
    timeout: float = 120,
    allow_timeout: bool = False,
) -> list[str] | None:
    cmd = ["taskset", "-c", str(cpu), binary, mode, str(reps), str(budget), *args]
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


def parallel(jobs: list, work) -> tuple[list, list]:
    todo: queue.Queue = queue.Queue()
    for item in enumerate(jobs):
        todo.put(item)
    done: list = []
    failures: list = []

    def worker(cpu: int) -> None:
        while True:
            try:
                index, job = todo.get_nowait()
            except queue.Empty:
                return
            try:
                row = work(index, job, cpu)
                if row is not None:
                    done.append(row)
            except Exception as exc:
                failures.append({"index": index, "job": job, "error": str(exc)})
                print(f"job failed: {job}: {exc}", file=sys.stderr)
                raise

    threads = [threading.Thread(target=worker, args=(cpu,)) for cpu in CPUS]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    return done, failures


def jobs_of(flat_dir: str, corpus: str) -> list[tuple[str, list[str], float]]:
    with open(f"{flat_dir}/inputs.json") as f:
        flats = [item["flat"] for item in json.load(f)]
    random.seed(7)
    nfas = sorted(set(random.sample(flats, 200)))
    pairs = [
        (lhs, lhs[: -len("-lhs.mata")] + "-rhs.mata")
        for lhs in glob.glob(f"{corpus}/nfa/automata_inclusion/*-lhs.mata")
    ]
    pairs = random.sample(sorted(p for p in pairs if os.path.exists(p[1])), 200)
    nfts = [
        f
        for d in ("reduce", "projection", "apply_language", "apply_literal")
        for f in glob.glob(f"{corpus}/nft/non-incremental-QF_SLIA-2023*/{d}/**/*.mata", recursive=True)
    ]
    nfts = random.sample(sorted(nfts), 400)
    random.seed(11)
    compositions = random.sample(sorted(glob.glob(f"{corpus}/nft/**/composition/**/*.mata", recursive=True)), 500)
    jobs = [(m, [f], 2e-5) for f in nfas for m in ("det", "intv_det", "compl_word", "intv_word")]
    jobs += [("lang_diff", list(p), 2e-5) for p in pairs]
    jobs += [(m, [f], 2e-5) for f in nfts for m in ("nft_det", "nft_compl")]
    jobs += [(m, [f], 5e-5) for f in compositions for m in ("compose", "compose_nj")]
    jobs += [("ta_det", [f"{n}:{seed}"], 2e-5) for n in (6, 7, 8, 9) for seed in range(1, 9)]
    return jobs


def main() -> int:
    flat_dir, corpus, out_json = sys.argv[1:4]
    variants = [v.split("=", 1) for v in sys.argv[4:]]

    def write_rows(rows: list, failures: list) -> None:
        with open(out_json, "w") as f:
            json.dump({"rows": rows, "failures": failures} if failures else rows, f, indent=0)

    def screen(_: int, job: tuple, cpu: int) -> tuple | None:
        mode, args, threshold = job
        fields = run(variants[0][1], mode, args, 1, 0, cpu, timeout=10, allow_timeout=True)
        return (mode, args) if fields is not None and float(fields[4]) >= threshold else None

    kept, failures = parallel(jobs_of(flat_dir, corpus), screen)
    if failures:
        write_rows([], failures)
        return 1

    def time(index: int, job: tuple, cpu: int) -> dict:
        mode, args = job
        shift = index % len(variants)
        row: dict = {"mode": mode, "args": args}
        sums = set()
        for name, binary in variants[shift:] + variants[:shift]:
            fields = run(binary, mode, args, 100, 0.3, cpu)
            row[name], row["size"] = float(fields[4]), int(fields[1])
            sums.add(fields[2])
        if len(sums) != 1:
            raise RuntimeError(f"results differ: {mode} {args}")
        return row

    rows, failures = parallel(kept, time)
    write_rows(rows, failures)
    if failures:
        return 1
    base = variants[0][0]
    for mode in sorted({row["mode"] for row in rows}):
        of_mode = [row for row in rows if row["mode"] == mode]
        cells = []
        for name, _ in variants[1:]:
            ratios = [row[name] / row[base] for row in of_mode]
            geomean = math.exp(sum(map(math.log, ratios)) / len(ratios))
            total = sum(row[name] for row in of_mode) / sum(row[base] for row in of_mode)
            cells.append(f"{name}/{base} {geomean:.3f} (sum {total:.3f})")
        print(f"{mode:11} {len(of_mode):5}  " + "  ".join(cells))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
