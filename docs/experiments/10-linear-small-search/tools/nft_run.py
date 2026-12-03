#!/usr/bin/env python3
"""Interleaved timing of the NFT cc-programs of several builds on a seeded sample of the NFT suite's inputs.

usage: nft_run.py [--seed N] <out.jsonl> <slug>...   (run from the automata-lib-bench root)

The programs of build <slug> are build/versions/mata/<slug>/mata/programs/nft-*. The experiments and arguments are
those of nft_sample.py. Per experiment, in the order of nft_sample.EXPS and from one random.Random(N) stream (N = 2
unless given), up to SAMPLE input files are drawn without replacement. Per instance, the first slug is probed once;
an instance it times out or fails on is skipped for all builds. Otherwise every build runs REPEAT times in a shuffled
order, pinned to one core of the worker. Metric 'operation': the sum of the program's 'operation' lines (the
cc-programs time every step of the operation as 'operation'). The 'result' line, where printed, is kept for the
agreement check of analyse.py.
"""

import glob
import json
import pathlib
import queue
import random
import shlex
import subprocess
import sys
import threading

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from nft_sample import EXPS

SAMPLE, TIMEOUT, REPEAT, MEMOUT_GB = 400, 30, 3, 3
CPUS = [2, 4, 6, 8, 10, 12]


def run_one(cmd, cpu):
    shell = f"ulimit -v {MEMOUT_GB << 20}; exec {cmd}"
    p = subprocess.Popen(
        ["taskset", "--cpu-list", str(cpu), "sh", "-c", shell],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    try:
        out, _ = p.communicate(timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        return {"status": "TO"}
    if p.returncode != 0:
        return {"status": f"ERR{p.returncode}", "out": out[-300:]}
    r = {"status": "ok", "operation": 0.0}
    for line in out.splitlines():
        k, _, v = line.partition(":")
        k, v = k.strip(), v.strip()
        if k == "operation":
            r["operation"] += float(v)
        elif k == "result":
            r["result"] = v
    # analyse.py's 'op' metric is overall - mataparsing - mataminterm: report the operation as 'overall'.
    r["overall"] = r["operation"]
    return r


def main(seed, outpath, slugs):
    rng = random.Random(seed)
    tasks = queue.Queue()
    for name, (program, args, pattern) in EXPS.items():
        files = sorted(glob.glob(pattern))
        for f in rng.sample(files, min(SAMPLE, len(files))):
            tasks.put((name, f, program, args))
    total, done, lock = tasks.qsize(), [0], threading.Lock()

    def command(slug, program, args, f):
        return shlex.join([f"build/versions/mata/{slug}/mata/programs/{program}", *args, f])

    def worker(cpu):
        wrng = random.Random(cpu)
        while True:
            try:
                name, f, program, args = tasks.get_nowait()
            except queue.Empty:
                return
            probe = run_one(command(slugs[0], program, args, f), cpu)
            if probe["status"] != "ok":
                res = {slugs[0]: [probe]}
            else:
                res = {s: [] for s in slugs}
                for _ in range(REPEAT):
                    order = list(slugs)
                    wrng.shuffle(order)
                    for s in order:
                        res[s].append(run_one(command(s, program, args, f), cpu))
            with lock:
                out.write(json.dumps({"exp": name, "inst": f, "res": res}) + "\n")
                out.flush()
                done[0] += 1
                if done[0] % 200 == 0:
                    print(f"{done[0]}/{total}", flush=True)

    with open(outpath, "a") as out:
        threads = [threading.Thread(target=worker, args=(c,)) for c in CPUS]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
    print(f"done {done[0]}/{total}", flush=True)


if __name__ == "__main__":
    argv = sys.argv[1:]
    seed = 2
    if argv[:1] == ["--seed"]:
        seed = int(argv[1])
        argv = argv[2:]
    if len(argv) < 2:
        sys.exit(__doc__)
    main(seed, argv[0], argv[1:])
