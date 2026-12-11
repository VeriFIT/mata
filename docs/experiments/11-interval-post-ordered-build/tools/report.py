#!/usr/bin/env python3
"""Regenerate the EXP-11 result tables from per-repeat CSV measurements."""

import argparse
import csv
import math
import statistics


def geometric_mean(values):
    return math.exp(statistics.mean(map(math.log, values)))


def micro(rows):
    repetitions = len({row["rep"] for row in rows})
    print(f"## Synthetic construction, {repetitions} interleaved repeats\n")
    print("| case | base median ns | candidate median ns | candidate/base geometric | range |")
    print("| --- | ---: | ---: | ---: | ---: |")
    for kind in dict.fromkeys(row["kind"] for row in rows):
        base = [int(row["ns"]) for row in rows if row["kind"] == kind and row["variant"] == "base"]
        candidate = [int(row["ns"]) for row in rows if row["kind"] == kind and row["variant"] == "candidate3"]
        ratios = [new / old for new, old in zip(candidate, base, strict=True)]
        print(
            f"| {kind} | {int(statistics.median(base))} | {int(statistics.median(candidate))} "
            f"| {geometric_mean(ratios):.4f} | {min(ratios):.4f}–{max(ratios):.4f} |"
        )


def replay(rows):
    variants = ("base", "base2", "candidate")
    repetitions = len({row["rep"] for row in rows})
    print(f"## Heavy replay, {repetitions} rotated repeats\n")
    print(
        "| input | base median ns | duplicate-base median ns | candidate median ns | candidate/base | duplicate/base |"
    )
    print("| --- | ---: | ---: | ---: | ---: | ---: |")
    for path in dict.fromkeys(row["path"] for row in rows):
        medians = {
            variant: statistics.median(
                int(row["ns"]) for row in rows if row["path"] == path and row["variant"] == variant
            )
            for variant in variants
        }
        print(
            f"| {path} | {int(medians['base'])} | {int(medians['base2'])} | {int(medians['candidate'])} "
            f"| {medians['candidate'] / medians['base']:.4f} | {medians['base2'] / medians['base']:.4f} |"
        )
    print("\n| ratio over per-repeat totals | geometric | median | range |")
    print("| --- | ---: | ---: | ---: |")
    for numerator, denominator in (
        ("base2", "base"),
        ("candidate", "base"),
        ("candidate", "base2"),
    ):
        ratios = []
        for rep in dict.fromkeys(row["rep"] for row in rows):
            totals = {
                variant: sum(int(row["ns"]) for row in rows if row["rep"] == rep and row["variant"] == variant)
                for variant in variants
            }
            ratios.append(totals[numerator] / totals[denominator])
        print(
            f"| {numerator}/{denominator} | {geometric_mean(ratios):.4f} "
            f"| {statistics.median(ratios):.4f} | {min(ratios):.4f}–{max(ratios):.4f} |"
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("micro", "replay"))
    parser.add_argument("csv_path")
    args = parser.parse_args()
    with open(args.csv_path, newline="") as stream:
        rows = list(csv.DictReader(stream))
    if args.mode == "micro":
        micro(rows)
    else:
        replay(rows)


if __name__ == "__main__":
    main()
