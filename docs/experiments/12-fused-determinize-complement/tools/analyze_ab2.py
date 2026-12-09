#!/usr/bin/env python3
import statistics
import sys
from collections import defaultdict

rows = defaultdict(lambda: defaultdict(list))
with open(sys.argv[1]) as results:
    for line in results:
        parts = line.split()
        if len(parts) < 4:
            continue
        rnd, arm, inst, val = parts[0], parts[1], parts[2], parts[3]
        if val != "DNF":
            rows[inst][arm].append(float(val))
        else:
            rows[inst][arm].append(None)


def med(vals):
    good = [v for v in vals if v is not None]
    return statistics.median(good) if good else None


print(
    f"{'instance':<42} {'cand_med':>10} {'par_med':>10} {'ctrl_med':>10} {'cand/par':>9} {'ctrl/par':>9} {'cDNF':>4} {'pDNF':>4}"
)
tot_c = tot_p = tot_k = 0.0
n_c = n_p = 0
for inst in sorted(rows):
    r = rows[inst]
    if "candidate" not in r or "parent" not in r:
        continue
    c = med(r["candidate"])
    p = med(r["parent"])
    k = med(r.get("parent-control", []))
    cdnf = sum(1 for v in r["candidate"] if v is None)
    pdnf = sum(1 for v in r["parent"] if v is None)
    if c is None or p is None:
        print(
            f"{inst:<42} {'DNF' if c is None else format(c, '.6f'):>10} {'DNF' if p is None else format(p, '.6f'):>10} {'-':>10} {'-':>9} {'-':>9} {cdnf:>4} {pdnf:>4}"
        )
        continue
    ratio = c / p
    kratio = (k / p) if k else float("nan")
    print(f"{inst:<42} {c:>10.6f} {p:>10.6f} {k if k else -1:>10.6f} {ratio:>9.3f} {kratio:>9.3f} {cdnf:>4} {pdnf:>4}")
    tot_c += c
    tot_p += p
    tot_k += k or 0
    n_c += 1
if n_p:
    print(
        f"{'TOTAL (comparable instances)':<42} {tot_c:>10.6f} {tot_p:>10.6f} {tot_k:>10.6f} {tot_c / tot_p:>9.3f} {tot_k / tot_p:>9.3f}"
    )
