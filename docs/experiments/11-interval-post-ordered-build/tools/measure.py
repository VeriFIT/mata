#!/usr/bin/env python3
"""Run the ordered-builder microbenchmark or transducer replay with interleaved variants."""

import argparse
import csv
import subprocess
from pathlib import Path


def parse_args():
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="mode", required=True)
    for mode in ("micro", "replay"):
        sub = subparsers.add_parser(mode)
        sub.add_argument("--bin-dir", type=Path, required=True)
        sub.add_argument("--output", type=Path, required=True)
        sub.add_argument("--cpu", type=int, required=True)
        sub.add_argument("--repeats", type=int, default=8 if mode == "micro" else 12)
    subparsers.choices["replay"].add_argument("inputs", nargs="+")
    return parser.parse_args()


def execution_order(rep, variants):
    if len(variants) == 2:
        return variants if rep % 2 == 0 else tuple(reversed(variants))
    order = variants[rep % len(variants) :] + variants[: rep % len(variants)]
    return tuple(reversed(order)) if rep % 2 else order


def run_variant(args, variant, position):
    executable = variant if args.mode == "micro" else f"{variant}-replay"
    command = ["taskset", "--cpu-list", str(args.cpu), str(args.bin_dir / executable)]
    if args.mode == "replay":
        command.extend(args.inputs)
    result = subprocess.run(command, check=True, text=True, capture_output=True)
    rows = []
    signature = []
    for line in result.stdout.splitlines():
        if args.mode == "micro":
            kind, entries, ns = line.split(",")
            rows.append({"kind": kind, "entries": entries, "ns": ns})
            signature.append((kind, entries))
        else:
            path, count, digest, ns = line.rsplit(",", 3)
            rows.append({"path": path, "count": count, "digest": digest, "ns": ns})
            signature.append((path, count, digest))
    for row in rows:
        row.update({"rep": args.rep, "position": position, "variant": variant})
    return rows, signature


def main():
    args = parse_args()
    variants = ("base", "candidate3") if args.mode == "micro" else ("base", "base2", "candidate")
    all_rows = []
    reference = None
    for rep in range(args.repeats):
        args.rep = rep
        for position, variant in enumerate(execution_order(rep, variants)):
            rows, signature = run_variant(args, variant, position)
            if reference is None:
                reference = signature
            elif signature != reference:
                raise RuntimeError(f"output mismatch in repetition {rep}, variant {variant}")
            all_rows.extend(rows)
    fields = ["rep", "position", "variant"]
    if args.mode == "micro":
        fields.extend(["kind", "entries", "ns"])
    else:
        fields.extend(["path", "count", "digest", "ns"])
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("w", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=fields)
        writer.writeheader()
        writer.writerows(all_rows)
    print(f"wrote {len(all_rows)} rows to {args.output}; all output signatures matched")


if __name__ == "__main__":
    main()
