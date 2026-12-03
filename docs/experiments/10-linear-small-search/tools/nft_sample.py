#!/usr/bin/env python3
"""Run a seeded sample of the NFT suite's inputs under the cc-programs of one build, counting searches or profiling.

usage: nft_sample.py <stats|perf> <programs dir> <out dir>   (run from the automata-lib-bench root)

<programs dir> holds the nft-* programs of one build (build/versions/mata/<slug>/mata/programs). Per experiment, in
the order below and from one random.Random(1) stream, up to 40 input files are sampled without replacement; every
instance runs under 'timeout 15'. The programs and arguments are those of suites/nft.toml that z3-noodler takes.
  stats: the programs are linked against the MATA_SEARCH_STATS build; <out dir>/<experiment>.txt collects histograms.
  perf:  one 'perf record --freq 2000' covers the whole sample and writes <out dir>/<experiment>.data.
"""

import glob
import os
import pathlib
import random
import shlex
import subprocess
import sys

NFT = "benchmarks/nfa-bench/benchmarks/nft/*"
# Order matters: all samples come from one random stream.
EXPS = {
    "nft-compose-pair": (
        "nft-compose",
        ["--jump=no-jump"],
        f"{NFT}/composition/pair/*.mata",
    ),
    "nft-length-formula-1-0": (
        "nft-compose",
        ["--jump=no-jump", "--sync=1,0", "--project-out=no", "--trim=yes"],
        f"{NFT}/composition/length_formula/sync_1_0/*.mata",
    ),
    "nft-apply-literal": (
        "nft-apply",
        ["--direction=forward", "--via=apply", "--jump=no-jump"],
        f"{NFT}/apply_literal/*.mata",
    ),
    "nft-apply-language": (
        "nft-apply",
        ["--direction=forward", "--via=apply", "--jump=no-jump"],
        f"{NFT}/apply_language/*.mata",
    ),
    "nft-apply-language-backward": (
        "nft-apply",
        ["--direction=backward", "--via=apply", "--jump=no-jump"],
        f"{NFT}/apply_language_backward/*.mata",
    ),
    "nft-project": (
        "nft-project",
        ["--keep=1", "--then=reduce"],
        f"{NFT}/projection/*.mata",
    ),
}
SAMPLE, TIMEOUT, FREQ = 40, 15, 2000


def main(mode, programs, out_dir):
    if mode not in ("stats", "perf"):
        sys.exit(f"unknown mode {mode!r}")
    perf = os.environ.get("PERF", "perf")
    programs = pathlib.Path(programs).resolve()
    out = pathlib.Path(out_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)
    rng = random.Random(1)
    for name, (program, args, pattern) in EXPS.items():
        files = sorted(glob.glob(pattern))
        if not files:
            sys.exit(f"no inputs match {pattern}")
        script = [
            f"timeout {TIMEOUT} {shlex.join([str(programs / program), *args, f])} >/dev/null 2>&1"
            for f in rng.sample(files, min(SAMPLE, len(files)))
        ]
        script.append("exit 0")
        commands = out / f"{name}.sh"
        commands.write_text("\n".join(script) + "\n")
        if mode == "stats":
            result = out / f"{name}.txt"
            result.unlink(missing_ok=True)
            subprocess.run(
                ["bash", str(commands)],
                check=True,
                env={**os.environ, "MATA_SEARCH_STATS": str(result)},
            )
        else:
            result = out / f"{name}.data"
            subprocess.run(
                [
                    perf,
                    "record",
                    "--quiet",
                    "--freq",
                    str(FREQ),
                    "--output",
                    str(result),
                    "--",
                    "bash",
                    str(commands),
                ],
                check=True,
            )
        print(name, result.stat().st_size if result.exists() else 0, flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:4])
