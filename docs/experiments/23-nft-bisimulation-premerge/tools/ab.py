#!/usr/bin/env python3
"""Interleaved A/B of reduce-probe binaries: per input, every binary in rotating order, pinned to one free CPU.

usage: ab.py <bin-dir> <out-dir> <list-file>
env: CPUS (comma-separated CPU list, default "2,3"), TIMEOUT (seconds per run, default 20).
Writes <out-dir>/<binary>.tsv for the binaries base and candidate: the probe output, or `path TIMEOUT`/`path ERROR`.
"""

import concurrent.futures
import os
import pathlib
import queue
import subprocess
import sys

BINARIES = ("base", "candidate")


def main() -> None:
    bin_dir, out, list_file = (
        pathlib.Path(sys.argv[1]),
        pathlib.Path(sys.argv[2]),
        pathlib.Path(sys.argv[3]),
    )
    cpus = os.environ.get("CPUS", "2,3").split(",")
    timeout = float(os.environ.get("TIMEOUT", "20"))
    files = [line for line in list_file.read_text().splitlines() if line]
    free: queue.Queue[str] = queue.Queue()
    for cpu in cpus:
        free.put(cpu)

    def run(item: tuple[int, str]) -> dict[str, str]:
        index, path = item
        cpu = free.get()
        texts = {}
        try:
            for offset in range(len(BINARIES)):
                binary = BINARIES[(index + offset) % len(BINARIES)]
                command = ["taskset", "--cpu-list", cpu, str(bin_dir / binary), path]
                try:
                    result = subprocess.run(
                        command,
                        capture_output=True,
                        text=True,
                        timeout=timeout,
                        check=False,
                    )
                    texts[binary] = result.stdout if result.returncode == 0 else f"{path}\tERROR\n"
                except subprocess.TimeoutExpired:
                    texts[binary] = f"{path}\tTIMEOUT\n"
        finally:
            free.put(cpu)
        return texts

    out.mkdir(parents=True, exist_ok=True)
    with (
        open(out / "base.tsv", "w") as base,
        open(out / "candidate.tsv", "w") as candidate,
    ):
        sinks = {"base": base, "candidate": candidate}
        with concurrent.futures.ThreadPoolExecutor(len(cpus)) as pool:
            for texts in pool.map(run, enumerate(files)):
                for binary, text in texts.items():
                    sinks[binary].write(text)
                    sinks[binary].flush()


if __name__ == "__main__":
    main()
