#!/usr/bin/env python3
"""Runs z3-noodler binaries on SMT-LIB files and seeds, one row per run.

usage: solver.py OUT.tsv TIMEOUT SEEDS NAME=Z3 [NAME=Z3 ...] < files

SEEDS is a comma-separated list of values of smt.random_seed. Every run is pinned to one of the CPUs in the environment
variable CPUS (default 2,3); the binaries run one after the other on the same CPU, in alternating order.
"""

import concurrent.futures
import os
import queue
import re
import subprocess
import sys
import zlib

UNSTABLE = re.compile("time|memory|rlimit|alloc")


def count(command):
    """Runs the command; returns its standard output, user instructions and seconds of CPU time."""
    perf = ["perf", "stat", "-x", ",", "-e", "instructions:u,task-clock:u"]
    result = subprocess.run([*perf, *command], capture_output=True, text=True, check=False)
    counters = {}
    for line in result.stderr.splitlines():
        fields = line.split(",")
        if len(fields) > 2 and fields[0].replace(".", "").isdigit():
            counters[fields[2].split(":")[0]] = float(fields[0])
    if len(counters) != 2:
        sys.exit(f"no counters for {command}: {result.stderr[-500:]}")
    return result.stdout, int(counters["instructions"]), round(counters["task-clock"] / 1000, 5)


def run(z3, path, seed, timeout, cpu):
    command = ["taskset", "--cpu-list", cpu, z3, "-st", f"-T:{timeout}", "model=false"]
    output, instructions, cpu_seconds = count([*command, f"smt.random_seed={seed}", path])
    answer = (output.split() or ["none"])[0]
    statistics = dict(re.findall(r":([\w.-]+)\s+([\d.]+)", output))
    # Equal statistics mean, very likely, the same search.
    search = sorted((k, v) for k, v in statistics.items() if not UNSTABLE.search(k))
    return [
        answer,
        instructions,
        cpu_seconds,
        int(statistics.get("noodler-final_checks", 0)),
        hex(zlib.crc32(repr(search).encode())),
    ]


def main():
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    out_path, timeout = sys.argv[1], int(sys.argv[2])
    seeds = [int(seed) for seed in sys.argv[3].split(",")]
    solvers = [argument.split("=", 1) for argument in sys.argv[4:]]
    files = [line.strip() for line in sys.stdin if line.strip()]
    missing = [path for path in files if not os.path.isfile(path)]
    if not files or missing:
        sys.exit(f"no input files, or missing ones: {missing[:3]}")
    count(["true"])  # Fails now if perf cannot count, not after the first long run.
    cpus = queue.Queue()
    for cpu in os.environ.get("CPUS", "2,3").split(","):
        cpus.put(cpu)

    def job(item):
        index, (path, seed) = item
        cpu = cpus.get()
        try:
            order = solvers if index % 2 == 0 else solvers[::-1]
            return [[path, seed, name, *run(z3, path, seed, timeout, cpu)] for name, z3 in order]
        finally:
            cpus.put(cpu)

    jobs = [(path, seed) for path in files for seed in seeds]
    header = "file seed solver answer instructions cpu_seconds final_checks search"
    with (
        open(out_path, "w", encoding="utf-8") as out,
        concurrent.futures.ThreadPoolExecutor(cpus.qsize()) as executor,
    ):
        print(*header.split(), sep="\t", file=out)
        try:
            for future in concurrent.futures.as_completed([executor.submit(job, item) for item in enumerate(jobs)]):
                for row in future.result():
                    print(*row, sep="\t", file=out, flush=True)
        except SystemExit as error:
            print(f"{error}\nstopping after the running jobs", file=sys.stderr, flush=True)
            executor.shutdown(wait=False, cancel_futures=True)
            sys.exit(1)


if __name__ == "__main__":
    main()
