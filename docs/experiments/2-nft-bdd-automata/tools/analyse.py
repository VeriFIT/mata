#!/usr/bin/env python3
"""Summarize symbolized NFA benchmarking results from automata-lib-bench.

usage: analyse.py RESULTS_ROOT BUILD/BASELINE...

For each family, use the merged CSV, or the newest repeats CSV if no merged
report exists. A row's automaton operands add unlabelled columns before the
measurement columns. Every BUILD/BASELINE pair is compared on two metrics:
  operation  the operations of the program;
  solve      operation plus turning the parsed guards into the library's own
             representation: 'construction', 'mataminterm' and
             'mataconstruction', whichever the build prints. Parsing is not
             included: it is the harness' front end, not the library.
Each ratio is over the instances where both builds finished with a positive
time: the geometric mean of per-instance ratios, and the ratio of summed times.
Comparisons have independent completed-instance populations. Instances of the
bits-wide families are also grouped by their number of variables k.
"""

import collections
import csv
import math
import re
import statistics
import sys
from pathlib import Path

if len(sys.argv) < 3:
    sys.exit(__doc__)
ROOT = Path(sys.argv[1])
PAIRS = []
for argument in sys.argv[2:]:
    build, separator, baseline = argument.partition("/")
    if not separator or not build or not baseline:
        sys.exit(f"expected BUILD/BASELINE, got {argument!r}")
    PAIRS.append((build, baseline))

PHASES = {"construction", "mataminterm", "mataconstruction"}
COLUMNS = {"operation", "runtime", "result", "minterms"} | PHASES
METRICS = ["operation", "solve"]
WIDTH = re.compile(r"/bits-wide/k(\d+)-")


def seconds(value):
    try:
        value = float(value)
    except (TypeError, ValueError):
        return None
    return value if math.isfinite(value) and value >= 0 else None


def read_family(csv_path):
    with csv_path.open(newline="") as csv_file:
        reader = csv.reader(csv_file, delimiter=";")
        header = next(reader)
        columns = []
        for index, column in enumerate(header[1:], start=1):
            method, separator, metric = column.rpartition("-")
            if separator and metric in COLUMNS:
                columns.append((index, method, metric))
        records = []
        for row in reader:
            operand_offset = len(row) - len(header)
            if operand_offset < 0:
                raise ValueError(f"{csv_path}:{reader.line_num} has fewer columns than the header")
            values = collections.defaultdict(dict)
            for index, method, metric in columns:
                values[method][metric] = row[index + operand_offset]
            records.append((row[0], values))
    return records


families = {}
for family_dir in sorted(path for path in ROOT.iterdir() if path.is_dir()):
    csv_paths = sorted(family_dir.glob("*.csv"))
    merged = [path for path in csv_paths if not path.name.endswith("-repeats.csv")]
    csv_paths = merged or csv_paths[-1:]
    if len(csv_paths) != 1:
        sys.exit(f"expected one merged CSV in {family_dir}, found {len(csv_paths)}")
    families[family_dir.name] = read_family(csv_paths[0])
if not families:
    sys.exit(f"no result directories in {ROOT}")

METHODS = sorted({method for records in families.values() for _, values in records for method in values})
for pair in PAIRS:
    for method in pair:
        if method not in METHODS:
            sys.exit(f"build {method!r} is missing from {ROOT}; known: {', '.join(METHODS)}")


def status(record):
    runtime = record.get("runtime", "")
    if runtime == "TO":
        return "timeouts"
    if runtime.startswith("MO"):
        return "memouts"
    if runtime.startswith("ERR"):
        return "errors"
    if runtime == "MISSING":
        return "unmeasured"
    if seconds(record.get("operation")) is None:
        return "errors"
    assert seconds(runtime) is not None, record
    return "solved"


def time(record, metric):
    """The record's time on @p metric; None if a printed phase does not parse."""
    total = seconds(record["operation"])
    if metric == "solve":
        for phase in PHASES & record.keys():
            if record[phase] == "":
                continue
            value = seconds(record[phase])
            if value is None:
                return None
            total += value
    return total


def groups(family, name):
    """The family, and for bits-wide instances also the family at their width."""
    yield family
    match = WIDTH.search(name)
    if match:
        yield f"{family} k={match.group(1)}"


group_names = []
totals = collections.defaultdict(collections.Counter)
disagreements = collections.Counter()
times = collections.defaultdict(list)
minterms = collections.defaultdict(list)
for family, records in families.items():
    for name, record in records:
        for group in groups(family, name):
            if group not in group_names:
                group_names.append(group)
            for method in METHODS:
                totals[group, method]["instances"] += 1
                totals[group, method][status(record[method])] += 1
                if status(record[method]) == "solved" and record[method].get("minterms", "").isdigit():
                    minterms[group, method].append(int(record[method]["minterms"]))
            for build, baseline in PAIRS:
                if status(record[build]) != "solved" or status(record[baseline]) != "solved":
                    continue
                for metric in METRICS:
                    build_time, baseline_time = time(record[build], metric), time(record[baseline], metric)
                    if build_time and baseline_time:
                        times[group, build, baseline, metric].append((build_time, baseline_time))
                build_answer = record[build].get("result", "")
                baseline_answer = record[baseline].get("result", "")
                if build_answer and baseline_answer and build_answer != baseline_answer:
                    disagreements[group, build, baseline] += 1
TOTAL = "**total**"
for build, baseline in PAIRS:
    for metric in METRICS:
        times[TOTAL, build, baseline, metric] = [
            pair for family in families for pair in times[family, build, baseline, metric]
        ]
    disagreements[TOTAL, build, baseline] = sum(disagreements[family, build, baseline] for family in families)
for method in METHODS:
    totals[TOTAL, method] = sum((totals[family, method] for family in families), collections.Counter())


def print_table(headers, rows):
    print("| " + " | ".join(headers) + " |")
    print("|" + "|".join("---" for _ in headers) + "|")
    for row in rows:
        print("| " + " | ".join(str(value) for value in row) + " |")


def ratio(value):
    """Keep tiny and huge ratios informative rather than rounding them to 0."""
    return f"{value:.2f}x" if 0.01 <= value < 100 else f"{value:.3g}x"


def ratios(pairs):
    if not pairs:
        return ["—", "—"]
    geomean = math.exp(sum(math.log(build / baseline) for build, baseline in pairs) / len(pairs))
    summed = sum(build for build, _ in pairs) / sum(baseline for _, baseline in pairs)
    return [ratio(geomean), ratio(summed)]


for metric in METRICS:
    print(f"## Pairwise `{metric}` ratios\n")
    print(
        "`build / baseline` on instances where both finished with positive times: the geometric mean of the "
        "per-instance ratios and the ratio of the summed times. A row with no such pair has no ratio.\n"
    )
    rows = []
    for build, baseline in PAIRS:
        for group in group_names + [TOTAL]:
            pairs = times[group, build, baseline, metric]
            rows.append([group, f"{build} / {baseline}", len(pairs)] + ratios(pairs))
    print_table(["family", "comparison", "timed pairs", "geomean", "sum"], rows)
    print()

print("## Completed instances and failures\n")
print("Unmeasured rows are pycobench's `MISSING`, not a completed run or a measured failure.\n")
status_names = ["solved", "instances", "timeouts", "memouts", "errors", "unmeasured"]
print_table(
    ["family", "build"] + status_names,
    [
        [group, method] + [totals[group, method][name] for name in status_names]
        for group in group_names + [TOTAL]
        for method in METHODS
    ],
)

counted = [(group, method) for group in group_names for method in METHODS if minterms[group, method]]
if counted:
    print("\n## Minterms of explicit-alphabet builds\n")
    print("Number of minterms of the shared alphabet, over the instances the build solved.\n")
    print_table(
        ["family", "build", "solved", "median", "max"],
        [
            [group, method, len(minterms[group, method])]
            + [int(statistics.median(minterms[group, method])), max(minterms[group, method])]
            for group, method in counted
        ],
    )

print("\n## Answer disagreements\n")
print("Distinct instances on which both completed builds printed different results; zero denotes none.\n")
print_table(
    ["family", "comparison", "disagreements"],
    [
        [group, f"{build} / {baseline}", disagreements[group, build, baseline]]
        for build, baseline in PAIRS
        for group in group_names + [TOTAL]
    ],
)
