"""Run the probed z3 with all dump probes enabled; one directory per instance.
Usage: dump.py <instance-list> <timeout> ; $SMT_BENCH is the smt-bench checkout, $DUMP_Z3 the probed binary."""

import concurrent.futures
import os
import resource
import shutil
import subprocess
import sys
import time

OUT = os.path.dirname(os.path.abspath(__file__))
BENCH = os.path.join(os.environ["SMT_BENCH"], "bench")
Z3 = os.environ.get("DUMP_Z3", os.path.join(OUT, "z3-probe"))


def limit():
    resource.setrlimit(resource.RLIMIT_AS, (8 << 30, 8 << 30))


def run(item):
    index, name = item
    d = os.path.join(OUT, f"i{index}")
    if os.path.isdir(d):
        shutil.rmtree(d)
    os.makedirs(d)
    env = dict(os.environ, MATA_DUMP_PROJ=d, MATA_DUMP_NOODLIFY=d, MATA_DUMP_APPLY=d)
    start = time.monotonic()
    try:
        out = subprocess.run(
            [Z3, name],
            cwd=BENCH,
            env=env,
            capture_output=True,
            text=True,
            timeout=int(sys.argv[2]),
            preexec_fn=limit,
            check=False,
        ).stdout.split("\n")[0]
    except subprocess.TimeoutExpired:
        out = "TO"
    files = os.listdir(d)
    return (
        index,
        name,
        out,
        round(time.monotonic() - start, 2),
        sum(f.startswith("p") for f in files),
        sum(f.startswith("t") and f.endswith("-nft.mata") for f in files),
        sum(f.startswith("a") and f.endswith("-nft.mata") for f in files),
    )


with open(sys.argv[1]) as f:
    names = [line.strip() for line in f if line.strip()]
with (
    concurrent.futures.ThreadPoolExecutor(8) as pool,
    open(os.path.join(OUT, "runs.csv"), "w") as csv,
):
    csv.write("index;name;result;seconds;projections;noodlify;apply\n")
    csv.writelines(";".join(map(str, row)) + "\n" for row in pool.map(run, enumerate(names)))
