#!/usr/bin/env python3
"""Run bench-nfaintv on automata-lib-bench; write one JSON object per instance.

usage: run.py <bench-nfaintv> <automata-lib-bench checkout> <out.jsonl>

Environment: TIMEOUT (seconds per representation and operation, default 60), MEM_GB (4), JOBS (8),
FAMILIES (comma-separated input basenames, default all), STRIDE_<family> (every N-th instance),
OPS (comma-separated operations of bench-nfaintv --ops, each run in its own process; default `product`).
"""

import glob
import json
import os
import queue
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

BENCH, ALB, OUT = sys.argv[1:4]
TIMEOUT = int(os.environ.get("TIMEOUT", "60"))
MEM = int(os.environ.get("MEM_GB", "4")) << 30
JOBS = int(os.environ.get("JOBS", "8"))
REPS = ("mata", "intv")
OPS = os.environ.get("OPS", "product").split(",")


def instances():
    for input_file in sorted(glob.glob(os.path.join(ALB, "inputs", "*.input"))):
        family = os.path.basename(input_file).removesuffix(".input")
        if "FAMILIES" in os.environ and family not in os.environ["FAMILIES"].split(","):
            continue
        stride = int(os.environ.get(f"STRIDE_{family}", "1"))
        with open(input_file) as input_file_stream:
            lines = [line.strip() for line in input_file_stream if line.strip() and not line.startswith("#")]
        for line in lines[::stride]:
            files = []
            for column in line.split(";"):
                if not column.endswith(".emp"):
                    files += sorted(glob.glob(os.path.join(ALB, column)))
            yield family, line, files


def run_op(rep, op, files, cpu, record):
    command = [
        sys.executable,
        "-c",
        (
            "import os, resource, sys; "
            "resource.setrlimit(resource.RLIMIT_AS, (int(sys.argv[1]),) * 2); "
            "os.execvp(sys.argv[2], sys.argv[2:])"
        ),
        str(MEM),
        "taskset",
        "--cpu-list",
        str(cpu),
        BENCH,
        "--rep",
        rep,
        "--ops",
        op,
        *files,
    ]
    try:
        proc = subprocess.run(
            command,
            check=False,
            capture_output=True,
            text=True,
            timeout=TIMEOUT,
        )
        status = "ok" if proc.returncode == 0 else f"exit {proc.returncode}"
        stdout = proc.stdout
    except subprocess.TimeoutExpired as expired:
        status = "timeout"
        stdout = expired.stdout.decode() if isinstance(expired.stdout, bytes) else (expired.stdout or "")
    for line in stdout.splitlines():
        parts = line.split()
        if parts[0] == "TIME":
            record["time"][parts[1]] = float(parts[3])
        elif parts[0] == "SIZE":
            size = [int(parts[3]), int(parts[4])]
            if parts[1] == "input":
                record["size"]["input"] = [a + b for a, b in zip(record["size"]["input"], size)]
            else:
                record["size"][parts[1]] = size
        elif parts[0] == "OUTCOME":
            record["outcome"] = [parts[1], parts[3]]
        elif parts[0] == "RESULT":
            record["results"][parts[1]] = int(parts[2])
        elif parts[0] == "SKIP":
            status = "skip: " + " ".join(parts[1:])
    record["op_status"][op] = status
    if "status" not in record:
        record["status"] = status


def run_rep(rep, files, cpu):
    record = {"time": {}, "size": {"input": [0, 0]}, "results": {}, "op_status": {}}
    for op in OPS:
        run_op(rep, op, files, cpu, record)
    return record


def run_instance(item, free_cpus):
    family, line, files = item
    cpu = free_cpus.get()
    try:
        reps = {rep: run_rep(rep, files, cpu) for rep in REPS}
    finally:
        free_cpus.put(cpu)
    return {"family": family, "instance": line, "reps": reps}


def main():
    items = list(instances())
    with open(OUT, "w") as out, ThreadPoolExecutor(JOBS) as pool:
        free_cpus = queue.Queue()
        for cpu in sorted(os.sched_getaffinity(0))[:JOBS]:
            free_cpus.put(cpu)
        futures = [pool.submit(run_instance, item, free_cpus) for item in items]
        for done, future in enumerate(futures):
            out.write(json.dumps(future.result()) + "\n")
            out.flush()
            if done % 200 == 0:
                print(done, "/", len(items), file=sys.stderr, flush=True)
        print(len(items), "/", len(items), file=sys.stderr, flush=True)


if __name__ == "__main__":
    main()
