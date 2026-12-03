#!/usr/bin/env python3
"""Run a seeded sample of the TACAS'24 Mata instances under one binary, either counting searches or profiling.

usage: sample.py <stats|perf> <binary> <out dir>   (run from the automata-lib-bench root; PERF selects perf)

Per experiment, in the order below and from one random.Random(1) stream, up to 40 lines of its input are sampled
without replacement (the same sample as EXP-1's profile.py). Every instance runs under 'timeout 15'.
  stats: the binary is the MATA_SEARCH_STATS build; <out dir>/<experiment>.txt collects its histograms.
  perf:  one 'perf record --freq 2000' covers the whole sample and writes <out dir>/<experiment>.data.
"""

import glob
import os
import pathlib
import random
import shlex
import subprocess
import sys

# Order matters: all samples come from one random stream.
EXPS = {
    "armc-incl": (
        "emp-programs/automata_inclusion.emp",
        "inputs/bench-double-automata-inclusion.input",
    ),
    "email-filter": (
        "emp-programs/email_filter.emp",
        "inputs/bench-quintuple-email-filter.input",
    ),
    "lia-explicit": (
        "emp-programs/complement.emp",
        "inputs/bench-single-presburger-explicit-complement.input",
    ),
    "lia-symbolic": (
        "emp-programs/complement.emp",
        "inputs/bench-single-presburger-complement.input",
    ),
    "regexps-det-min": (
        "emp-programs/determinize-minimize.emp",
        "inputs/bench-regexps_union.input",
    ),
    "noodler-compl": (
        "emp-programs/complement.emp",
        "inputs/bench-single-z3-noodler.input",
    ),
    "noodler-concat": (
        "emp-programs/concat.emp",
        "inputs/bench-single-z3-noodler.input",
    ),
    "noodler-inter": (
        "emp-programs/bool_comb_intersect.emp",
        "inputs/bench-variadic-z3-noodler-intersect.input",
    ),
    "param-inter": (
        "emp-programs/bool_comb_inter_sat.emp",
        "inputs/bench-double-bool-comb-cox.input",
    ),
    "param-union": (
        "emp-programs/bool_comb_union.emp",
        "inputs/bench-double-bool-comb-cox.input",
    ),
    "param-diff": (
        "emp-programs/bool_comb_diff_sat.emp",
        "inputs/bench-double-bool-comb-cox.input",
    ),
    # Every line brings its own program in the first column; the others are globs of automata.
    "b-smt": (None, "inputs/bench-variadic-bool-comb-ere.input"),
}
SAMPLE, TIMEOUT, FREQ = 40, 15, 2000


def main(mode, binary, out_dir):
    if mode not in ("stats", "perf"):
        sys.exit(f"unknown mode {mode!r}")
    perf = os.environ.get("PERF", "perf")
    out = pathlib.Path(out_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)
    rng = random.Random(1)
    for name, (program, src) in EXPS.items():
        with open(src) as file:
            lines = [line.strip() for line in file if line.strip()]
        script = []
        for line in rng.sample(lines, min(SAMPLE, len(lines))):
            fields = line.split(";")
            if program is None:
                args = [fields[0]]
                for pattern in fields[1:]:
                    matches = sorted(glob.glob(pattern))
                    if not matches:
                        print(f"warning: no files match {pattern}", file=sys.stderr)
                    args += matches
            else:
                # The variadic inputs (noodler-inter) hold globs; expand them here so every argument is quoted.
                args = [program] + [f for field in fields for f in (sorted(glob.glob(field)) or [field])]
            script.append(f"timeout {TIMEOUT} {shlex.join([binary, *args])} >/dev/null 2>&1")
        # A timed-out or failing instance is expected; only a failure of the runner itself stops the run.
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
