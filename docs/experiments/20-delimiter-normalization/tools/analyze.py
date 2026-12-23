"""Summarize ab.py output: best-of-reps per (instance, binary); per set and family; same-binary spread."""

import collections
import csv
import statistics
import sys

CAP = float(sys.argv[2])
with open(sys.argv[1], newline="") as results:
    rows = list(csv.DictReader(results, delimiter=";"))
samples = collections.defaultdict(lambda: collections.defaultdict(list))
answers = collections.defaultdict(lambda: collections.defaultdict(set))
meta = {}
for r in rows:
    key = r["instance"]
    meta[key] = (r["set"], r["family"])
    solved = r["answer"] in {"sat", "unsat"}
    samples[key][r["binary"]].append(float(r["runtime"]) if solved else 2 * CAP)
    answers[key][r["binary"]].add(r["answer"])

disagree = [k for k, a in answers.items() if {"sat", "unsat"} <= (a["on"] | a["off"])]
print("instances", len(samples), "rows", len(rows), "sat/unsat disagreements", disagree)


def summary(keys, label):
    pairs = [(min(samples[k]["off"]), min(samples[k]["on"])) for k in keys if samples[k]["off"] and samples[k]["on"]]
    if not pairs:
        return
    solved_off = sum(o < CAP for o, _ in pairs)
    solved_on = sum(n < CAP for _, n in pairs)
    both = [(o, n) for o, n in pairs if o < CAP and n < CAP]
    gained = sum(o >= CAP > n for o, n in pairs)
    lost = sum(n >= CAP > o for o, n in pairs)
    par2_off, par2_on = sum(o for o, _ in pairs), sum(n for _, n in pairs)
    ratios = sorted(n / o for o, n in both)
    geo = statistics.geometric_mean(ratios) if ratios else float("nan")
    q = (lambda p: ratios[min(len(ratios) - 1, int(p * len(ratios)))]) if ratios else (lambda p: float("nan"))
    print(
        f"{label:28} n={len(pairs):4} solved off/on {solved_off}/{solved_on} +{gained}/-{lost} "
        f"PAR2 off {par2_off:9.2f} on {par2_on:9.2f} | both={len(both)} geomean on/off {geo:.4f} "
        f"p10 {q(0.1):.3f} med {q(0.5):.3f} p90 {q(0.9):.3f} >1.1x faster {sum(r < 1 / 1.1 for r in ratios)} "
        f">1.1x slower {sum(r > 1.1 for r in ratios)}"
    )


for s in sorted({m[0] for m in meta.values()}):
    keys = [k for k in samples if meta[k][0] == s]
    summary(keys, f"[{s}]")
    for fam in sorted({meta[k][1] for k in keys}):
        summary([k for k in keys if meta[k][1] == fam], f"  {s}/{fam}")

# same-binary noise: max/min across reps for solved samples
spread = [
    max(v) / min(v) for k in samples for b, v in samples[k].items() if len(v) > 1 and max(v) < CAP and min(v) > 0.05
]
if spread:
    spread.sort()
    print(f"same-binary rep max/min: median {statistics.median(spread):.3f} p90 {spread[int(0.9 * len(spread))]:.3f}")
