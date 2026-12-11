#!/usr/bin/env python3
"""Summarize the JSONL from run.py as Markdown tables.

usage: analyze.py <results.jsonl>
"""

import collections
import json
import math
import sys


def geomean(values):
    values = [v for v in values if v > 0]
    return math.exp(sum(math.log(v) for v in values) / len(values)) if values else float("nan")


def ratio(rows):
    total = sum(row[0] for row in rows) / sum(row[1] for row in rows)
    return f"{geomean([a / b for a, b in rows if b > 0]):.3f} ({total:.3f})"


def print_status(records):
    print("## Status\n")
    print("| family | ok | timeout | skip | other |")
    print("|---|---:|---:|---:|---:|")
    for family in sorted({r["family"] for r in records}):
        counts = collections.Counter()
        for record in records:
            if record["family"] != family:
                continue
            status = record["reps"]["mata"]["status"]
            counts[status if status in ("ok", "timeout") else "skip" if status.startswith("skip") else "other"] += 1
        print(f"| {family} | {counts['ok']} | {counts['timeout']} | {counts['skip']} | {counts['other']} |")


def print_differences(records):
    differing = 0
    for record in records:
        mata = record["reps"]["mata"].get("outcome")
        intv = record["reps"]["intv"].get("outcome")
        if mata is not None and intv is not None and mata != intv:
            differing += 1
            print(f"- {record['family']} {record['instance']}: {intv} != {mata}")
        mata_results = record["reps"]["mata"].get("results", {})
        intv_results = record["reps"]["intv"].get("results", {})
        for op in sorted(mata_results.keys() & intv_results.keys()):
            if mata_results[op] != intv_results[op]:
                differing += 1
                print(f"- {op} {record['family']} {record['instance']}: {intv_results[op]} != {mata_results[op]}")
    print(f"\n{differing} differing outcomes.\n")


def print_label_entries(records):
    print("## Label entries, intv / mata\n")
    print("Geometric mean of per-instance ratios; total ratio in parentheses. Entries are symbol posts in mata and")
    print("interval posts in the interval automaton.\n")
    print("| family | instances | input | product |")
    print("|---|---:|---:|---:|")
    for family in sorted({r["family"] for r in records}):
        for population in ("input", "product"):
            rows = []
            for record in records:
                if record["family"] == family:
                    mata = record["reps"]["mata"]["size"].get(population, [None])[0]
                    intv = record["reps"]["intv"]["size"].get(population, [None])[0]
                    if mata and intv:
                        rows.append((intv, mata))
            if population == "input":
                input_rows = rows
            elif rows:
                print(f"| {family} | {len(rows)} | {ratio(input_rows)} | {ratio(rows)} |")


def print_times(records):
    print("\n## Time, intv / mata\n")
    print("Geometric mean of per-instance ratios; total ratio in parentheses. Below 1 means intv is faster.\n")
    print("| family | operation | instances | total mata [s] | ratio |")
    print("|---|---|---:|---:|---:|")
    operations = sorted({op for r in records for rep in r["reps"].values() for op in rep["time"]} - {"convert"})
    for family in sorted({r["family"] for r in records}):
        for operation in operations:
            rows = []
            for record in records:
                if record["family"] == family:
                    mata = record["reps"]["mata"]["time"].get(operation)
                    intv = record["reps"]["intv"]["time"].get(operation)
                    if mata is not None and intv is not None:
                        rows.append((intv, mata))
            if rows:
                print(f"| {family} | {operation} | {len(rows)} | {sum(b for _, b in rows):.3f} | {ratio(rows)} |")


def main():
    with open(sys.argv[1]) as stream:
        records = [json.loads(line) for line in stream]
    print_status(records)
    print_differences(records)
    print_label_entries(records)
    print_times(records)


if __name__ == "__main__":
    main()
