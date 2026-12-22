#!/usr/bin/env python3
"""Runs mata-core-bench over a corpus taken from automata-lib-bench, and summarizes the results.

bench.py corpus --alb ALB_ROOT --out DIR [--cap N] [--jobs J]
    Loads the NFA instances of automata-lib-bench (its inputs/bench-*.input lists, plus the
    z3-noodler-reduce and ws1s families) into DIR/groups/<family>/<n>.grp, each group of automata
    mintermized together, at most N groups per family, and lists them in DIR/manifest.tsv.

bench.py run --corpus DIR --op OP [--op OP ...] --out RESULTS.jsonl [--jobs J] [--timeout S]
             [--budget S] [--check-only] [--control] [--family F ...] [--cap N]
             [--skip-timeouts-from EARLIER.jsonl ...]
    Runs each operation on the corpus: an operation of one input on every automaton (each .mata file
    once), an operation of k inputs on the first k automata of each group of at least k, except the
    runs that timed out in EARLIER.jsonl; with --cap, on at most N of them per family, evenly spread.
    Workers are pinned one per CPU of the process's affinity (run under automata-lib-bench's
    scripts/cpu_slots.py). Appends one JSON object per run to RESULTS.jsonl; runs already there are
    skipped. The usual sequence is a --check-only run with a short timeout, then a timing run with
    --skip-timeouts-from the check run and a longer timeout.

bench.py report RESULTS.jsonl [--min-time S]
    Per operation and family: runs, mismatches, timeouts, and the geometric mean of Rust/C++ time
    ratios over the runs where libmata took at least S seconds (default 1e-4); the "families" row is
    the geometric mean of the family means, each family weighing the same.
"""

import argparse
import concurrent.futures
import glob
import json
import math
import os
import queue
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_BINARY = HERE.parent.parent / "target" / "bench-native" / "mata-core-bench"

# Families from automata-lib-bench's NFA input lists, plus the directories its suites glob.
EXTRA_GLOBS = {
    "z3-noodler-reduce": "benchmarks/nfa-bench/benchmarks/nfa/z3-noodler-reduce/*/*.mata",
    "ws1s": "benchmarks/nfa-bench/benchmarks/nfa/ws1s/**/*.mata",
}


def family_of(input_list):
    name = Path(input_list).stem
    for prefix in (
        "bench-double-",
        "bench-quintuple-",
        "bench-single-",
        "bench-variadic-",
        "bench-",
    ):
        if name.startswith(prefix):
            return name[len(prefix) :]
    return name


def alb_groups(alb):
    """(family, [paths]) for every instance, in the order of the lists."""
    for input_list in sorted(glob.glob(str(alb / "inputs" / "bench-*.input"))):
        family = family_of(input_list)
        for line in Path(input_list).read_text().splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            paths = []
            for column in line.split(";"):
                if column.endswith(".emp"):
                    continue
                matches = sorted(glob.glob(str(alb / column))) if "*" in column else [str(alb / column)]
                paths.extend(matches)
            if paths:
                yield family, paths
    for family, pattern in EXTRA_GLOBS.items():
        for path in sorted(glob.glob(str(alb / pattern), recursive=True)):
            yield family, [path]


def sample(items, cap):
    """At most cap items, evenly spread."""
    if cap is None or len(items) <= cap:
        return items
    step = len(items) / cap
    return [items[int(i * step)] for i in range(cap)]


def cmd_corpus(args):
    out = Path(args.out)
    by_family = {}
    for family, paths in alb_groups(Path(args.alb)):
        by_family.setdefault(family, []).append(paths)
    jobs = []
    for family, groups in by_family.items():
        for index, paths in enumerate(sample(groups, args.cap)):
            target = out / "groups" / family / f"{index:05}.grp"
            jobs.append((family, target, paths))
    (out / "groups").mkdir(parents=True, exist_ok=True)

    def prep(job):
        _, target, paths = job
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.exists():
            return job, "ok"
        try:
            done = subprocess.run(
                [str(args.binary), "prep", str(target), *paths],
                capture_output=True,
                text=True,
                timeout=args.timeout,
                check=False,
            )
        except subprocess.TimeoutExpired:
            return job, "timeout"
        return job, "ok" if done.returncode == 0 else "error: " + done.stderr.strip()[-200:]

    rows = []
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for (family, target, paths), status in pool.map(prep, jobs):
            if status == "ok":
                rows.append(f"{family}\t{target.relative_to(out)}\t{len(paths)}\t{';'.join(paths)}")
            else:
                print(f"{target}: {status}", file=sys.stderr)
    (out / "manifest.tsv").write_text("\n".join(rows) + "\n")
    print(f"{len(rows)} groups of {len(jobs)} in {out}")


def operations(binary):
    listed = subprocess.run([str(binary), "list"], capture_output=True, text=True, check=True).stdout
    return {name: int(arity) for name, arity, *_ in (line.split() for line in listed.splitlines())}


def units(corpus, arity, families):
    """(family, group file, member, source) to run an operation of the given arity on.

    A group of several files has one member per file (each file once over the corpus); a group of one file
    has one member per automaton in it, its count in the manifest. An operation of arity 0 takes the whole
    group.
    """
    seen = set()
    for line in (corpus / "manifest.tsv").read_text().splitlines():
        family, group, count, paths = line.split("\t")
        if families and family not in families:
            continue
        paths = paths.split(";")
        count = int(count)
        if arity == 0:
            yield family, corpus / group, 0, paths[0]
        elif arity == 1:
            for member in range(count):
                source = paths[member] if len(paths) == count else f"{paths[0]}#{member}"
                if source not in seen:
                    seen.add(source)
                    yield family, corpus / group, member, source
        elif count >= arity:
            sources = paths[:arity] if len(paths) == count else [f"{paths[0]}#{i}" for i in range(arity)]
            yield family, corpus / group, 0, ";".join(sources)


def cmd_run(args):
    corpus = Path(args.corpus)
    arities = operations(args.binary)
    out = Path(args.out)
    done = set()
    if out.exists():
        for line in out.read_text().splitlines():
            record = json.loads(line)
            done.add((record["op"], record["instance"], record["member"]))
    # Runs that timed out in an earlier (check-only) run: the timing run would only time out again.
    hopeless = set()
    for path in args.skip_timeouts_from or []:
        for line in Path(path).read_text().splitlines():
            record = json.loads(line)
            if "timeout" in record:
                hopeless.add((record["op"], record["instance"], record["member"]))
    cpus = sorted(os.sched_getaffinity(0))
    jobs = min(args.jobs or len(cpus), len(cpus))
    free_cpus = queue.Queue()
    for cpu in cpus[:jobs]:
        free_cpus.put(cpu)

    todo = []
    for op in args.op:
        if op not in arities:
            sys.exit(f"unknown operation {op}; mata-core-bench list names {sorted(arities)}")
        by_family = {}
        for unit in units(corpus, arities[op], args.family):
            by_family.setdefault(unit[0], []).append(unit)
        for family_units in by_family.values():
            for family, group, member, source in sample(family_units, args.cap):
                key = (op, str(group), member)
                if key not in done and key not in hopeless:
                    todo.append((op, family, group, member, source))

    def work(item):
        op, family, group, member, source = item
        cpu = free_cpus.get()
        try:
            os.sched_setaffinity(0, {cpu})
            command = [
                str(args.binary),
                "run",
                op,
                str(group),
                "--member",
                str(member),
                "--budget",
                str(args.budget),
            ]
            if args.check_only:
                command.append("--check-only")
            if args.control:
                command.append("--control")
            record = {"op": op, "instance": str(group), "member": member}
            try:
                done = subprocess.run(
                    command,
                    capture_output=True,
                    text=True,
                    timeout=args.timeout,
                    check=False,
                )
                if done.returncode == 0 and done.stdout.strip():
                    record = json.loads(done.stdout)
                else:
                    record["error"] = (done.stderr.strip() or f"exit {done.returncode}")[-300:]
            except subprocess.TimeoutExpired:
                record["timeout"] = args.timeout
            record["family"] = family
            record["source"] = source
            return record
        finally:
            os.sched_setaffinity(0, cpus)
            free_cpus.put(cpu)

    print(f"{len(todo)} runs on {jobs} CPUs {cpus[:jobs]}", file=sys.stderr)
    with out.open("a") as sink, concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for count, record in enumerate(pool.map(work, todo), 1):
            sink.write(json.dumps(record) + "\n")
            sink.flush()
            if record.get("ok") is False or "error" in record:
                print(
                    f"{record['op']} {record['source']}: {record.get('error', 'MISMATCH')}",
                    file=sys.stderr,
                )
            if count % 200 == 0:
                print(f"{count}/{len(todo)}", file=sys.stderr)


def geomean(values):
    return math.exp(sum(math.log(v) for v in values) / len(values)) if values else float("nan")


def quantile(values, q):
    values = sorted(values)
    return values[min(len(values) - 1, int(q * len(values)))] if values else float("nan")


def summarize(rs, min_time):
    """Counts and ratios of the runs rs of one operation."""
    ran = [r for r in rs if "ok" in r]
    timed = [r for r in ran if r["ok"] and "rust" in r and r["cpp"] >= min_time]
    ratios = [r["rust"] / r["cpp"] for r in timed]
    return {
        "runs": len(rs),
        "bad": sum(1 for r in ran if not r["ok"]),
        "failed": sum(1 for r in rs if "error" in r or "timeout" in r),
        "timed": len(timed),
        "ratios": ratios,
        "control": [r["cpp2"] / r["cpp"] for r in timed if "cpp2" in r],
        "total": sum(r["rust"] for r in timed) / sum(r["cpp"] for r in timed) if timed else float("nan"),
    }


def cmd_report(args):
    groups = {}
    for path in args.results:
        for line in Path(path).read_text().splitlines():
            record = json.loads(line)
            groups.setdefault(record["op"], {}).setdefault(record.get("family", "?"), []).append(record)
    if args.summary:
        # One row per operation; every family weighs the same in the family mean.
        print(
            "| op | runs | mismatch | error/timeout | timed | families | rust/cpp by family | rust/cpp all "
            "| p10 | p90 | total rust/cpp | cpp2/cpp |"
        )
        print("|" + "---|" * 12)
        for op, families in sorted(groups.items()):
            family_means = [
                geomean(s["ratios"]) for s in (summarize(rs, args.min_time) for rs in families.values()) if s["ratios"]
            ]
            s = summarize([r for rs in families.values() for r in rs], args.min_time)
            print(
                f"| {op} | {s['runs']} | {s['bad']} | {s['failed']} | {s['timed']} | {len(family_means)} "
                f"| {geomean(family_means):.3f} | {geomean(s['ratios']):.3f} | {quantile(s['ratios'], 0.1):.3f} "
                f"| {quantile(s['ratios'], 0.9):.3f} | {s['total']:.3f} | {geomean(s['control']):.3f} |"
            )
        return
    header = "| op | family | runs | mismatch | error/timeout | timed | rust/cpp geomean | p10 | p90 | total rust/cpp | cpp2/cpp |"
    print(header)
    print("|" + "---|" * (header.count("|") - 1))
    for op, families in sorted(groups.items()):
        rows = sorted(families.items()) + [("ALL", [r for rs in families.values() for r in rs])]
        family_means = []
        for family, rs in rows:
            s = summarize(rs, args.min_time)
            if family != "ALL" and s["ratios"]:
                family_means.append(geomean(s["ratios"]))
            print(
                f"| {op} | {family} | {s['runs']} | {s['bad']} | {s['failed']} | {s['timed']} "
                f"| {geomean(s['ratios']):.3f} | {quantile(s['ratios'], 0.1):.3f} | {quantile(s['ratios'], 0.9):.3f} "
                f"| {s['total']:.3f} | {geomean(s['control']):.3f} |"
            )
        # Every family weighs the same, however many instances it has.
        print(f"| {op} | families | | | | {len(family_means)} | {geomean(family_means):.3f} | | | | |")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    sub = parser.add_subparsers(dest="command", required=True)

    corpus = sub.add_parser("corpus")
    corpus.add_argument("--alb", type=Path, required=True)
    corpus.add_argument("--out", type=Path, required=True)
    corpus.add_argument("--cap", type=int, default=150)
    corpus.add_argument("--jobs", type=int, default=8)
    corpus.add_argument("--timeout", type=float, default=120)

    run = sub.add_parser("run")
    run.add_argument("--corpus", type=Path, required=True)
    run.add_argument("--op", action="append", required=True)
    run.add_argument("--out", type=Path, required=True)
    run.add_argument("--jobs", type=int)
    run.add_argument("--timeout", type=float, default=20)
    run.add_argument("--budget", type=float, default=0.3)
    run.add_argument("--check-only", action="store_true")
    run.add_argument("--control", action="store_true")
    run.add_argument("--family", action="append")
    run.add_argument(
        "--cap",
        type=int,
        help="at most this many runs per family and operation, evenly spread",
    )
    run.add_argument(
        "--skip-timeouts-from",
        action="append",
        type=Path,
        help="skip the runs that timed out in this results file (repeatable)",
    )

    report = sub.add_parser("report")
    report.add_argument("results", type=Path, nargs="+")
    report.add_argument("--summary", action="store_true", help="one row per operation")
    report.add_argument("--min-time", type=float, default=1e-4)

    args = parser.parse_args()
    {"corpus": cmd_corpus, "run": cmd_run, "report": cmd_report}[args.command](args)


if __name__ == "__main__":
    main()
