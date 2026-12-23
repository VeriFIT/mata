"""Interleaved on/off timing on instances listed in <list> (CSV with instance;family;set).

Run under cpu_slots.py: one worker per CPU in ALB_CPUS, each solver pinned to its worker's CPU.
Usage: ab.py <list.csv> <out.csv> <reps> <cap-seconds>
"""

import csv
import os
import pathlib
import queue
import resource
import subprocess
import sys
import threading
import time

BENCH = pathlib.Path(os.environ["BENCH"])
OUT = pathlib.Path(os.environ.get("OUT", pathlib.Path(__file__).resolve().parent))
LIST, RESULT, REPS, CAP = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
CPUS = os.environ["ALB_CPUS"].split(",")
if not BENCH.is_dir():
    sys.exit(f"BENCH is not a directory: {BENCH}")
for binary in ("off", "on"):
    if not os.access(OUT / f"z3-{binary}", os.X_OK):
        sys.exit(f"missing solver: {OUT / f'z3-{binary}'}")
finished = []  # CPUs whose worker drained the queue; a worker that raised is missing.


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS, (8 * 1024**3, 8 * 1024**3))


def solve(binary, instance, cpu):
    start = time.perf_counter()
    try:
        p = subprocess.run(
            [
                "taskset",
                "--cpu-list",
                cpu,
                str(OUT / f"z3-{binary}"),
                f"-T:{CAP}",
                str(BENCH / instance),
            ],
            cwd=BENCH,
            capture_output=True,
            text=True,
            timeout=CAP + 10,
            preexec_fn=limit_memory,
            check=False,
        )
        answer = next(
            (l.strip() for l in p.stdout.splitlines() if l.strip() in {"sat", "unsat", "unknown"}),
            "none",
        )
    except subprocess.TimeoutExpired:
        answer = "timeout"
    return time.perf_counter() - start, answer


with open(LIST, newline="") as instances:
    rows = list(csv.DictReader(instances, delimiter=";"))
jobs = queue.Queue()
for i, row in enumerate(rows):
    jobs.put((i, row))
lock = threading.Lock()


def worker(cpu):
    run_jobs(cpu)
    finished.append(cpu)


def run_jobs(cpu):
    while True:
        try:
            i, row = jobs.get_nowait()
        except queue.Empty:
            return
        for rep in range(REPS):
            order = ("off", "on") if (i + rep) % 2 == 0 else ("on", "off")
            for binary in order:
                t, answer = solve(binary, row["instance"], cpu)
                with lock:
                    writer.writerow(
                        [
                            row["instance"],
                            row["family"],
                            row["set"],
                            binary,
                            rep,
                            f"{t:.4f}",
                            answer,
                        ]
                    )
                    out.flush()


with open(RESULT, "w", newline="") as out:
    writer = csv.writer(out, delimiter=";")
    writer.writerow(["instance", "family", "set", "binary", "repeat", "runtime", "answer"])
    threads = [threading.Thread(target=worker, args=(cpu,)) for cpu in CPUS]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
if len(finished) != len(CPUS):
    sys.exit("a worker failed; results are incomplete")
