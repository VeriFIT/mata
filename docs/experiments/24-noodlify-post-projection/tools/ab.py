"""Interleaved A/B of z3 binaries: ab.py <instances> <timeout> <reps> <out.csv> <bin>...
One free CPU per job, taken from $AB_CPUS (default 16-27) and returned afterwards. $SMT_BENCH is the smt-bench checkout."""

import concurrent.futures
import os
import queue
import resource
import subprocess
import sys
import time

BENCH = os.path.join(os.environ["SMT_BENCH"], "bench")
with open(sys.argv[1]) as f:
    names = [line.strip() for line in f if line.strip()]
timeout, reps, out, bins = (
    float(sys.argv[2]),
    int(sys.argv[3]),
    sys.argv[4],
    sys.argv[5:],
)
cpus = queue.Queue()
for cpu in os.environ.get("AB_CPUS", "16-27").split(","):
    lo, _, hi = cpu.partition("-")
    for c in range(int(lo), int(hi or lo) + 1):
        cpus.put(c)


def limit():
    resource.setrlimit(resource.RLIMIT_AS, (8 << 30, 8 << 30))


def job(name):
    cpu = cpus.get()
    rows = []
    try:
        for rep in range(reps):
            for b in bins if rep % 2 == 0 else reversed(bins):
                start = time.monotonic()
                try:
                    res = subprocess.run(
                        ["taskset", "--cpu-list", str(cpu), b, name],
                        cwd=BENCH,
                        capture_output=True,
                        text=True,
                        timeout=timeout,
                        preexec_fn=limit,
                        check=False,
                    ).stdout.split("\n")[0]
                except subprocess.TimeoutExpired:
                    res = "TO"
                rows.append(
                    (
                        name,
                        os.path.basename(b),
                        rep,
                        res or "ERR",
                        round(time.monotonic() - start, 3),
                    )
                )
    finally:
        cpus.put(cpu)
    return rows


with concurrent.futures.ThreadPoolExecutor(cpus.qsize()) as pool, open(out, "w") as f:
    f.write("name;bin;rep;result;seconds\n")
    for rows in pool.map(job, names):
        f.writelines(";".join(map(str, r)) + "\n" for r in rows)
        f.flush()
