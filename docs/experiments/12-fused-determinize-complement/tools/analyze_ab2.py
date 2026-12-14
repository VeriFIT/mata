#!/usr/bin/env python3
import math
import statistics
import sys
from collections import defaultdict

# Lines: <round> <arm> <instance> <seconds|DNF|FAIL>. DNF (timeout) and FAIL (probe error) runs carry no time.
rows = defaultdict(lambda: defaultdict(list))
with open(sys.argv[1]) as results:
    for line in results:
        parts = line.split()
        if len(parts) < 4:
            continue
        rnd, arm, inst, val = parts[0], parts[1], parts[2], parts[3]
        rows[inst][arm].append(None if val in ("DNF", "FAIL") else float(val))


def med(vals):
    good = [v for v in vals if v is not None]
    return statistics.median(good) if good else None


def fmt(v):
    return "DNF" if v is None else format(v, ".6f")


print(
    f"{'instance':<42} {'cand_med':>10} {'par_med':>10} {'ctrl_med':>10} {'cand/par':>9} {'ctrl/par':>9} "
    f"{'cDNF':>4} {'pDNF':>4}"
)
tot_c = tot_p = tot_k = 0.0
ratios = []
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
        print(f"{inst:<42} {fmt(c):>10} {fmt(p):>10} {'-':>10} {'-':>9} {'-':>9} {cdnf:>4} {pdnf:>4}")
        continue
    ratio = c / p
    kratio = (k / p) if k else float("nan")
    print(f"{inst:<42} {c:>10.6f} {p:>10.6f} {k if k else -1:>10.6f} {ratio:>9.3f} {kratio:>9.3f} {cdnf:>4} {pdnf:>4}")
    tot_c += c
    tot_p += p
    tot_k += k or 0
    ratios.append(ratio)
if ratios:
    print(
        f"{'TOTAL (comparable instances)':<42} {tot_c:>10.6f} {tot_p:>10.6f} {tot_k:>10.6f} {tot_c / tot_p:>9.3f} "
        f"{tot_k / tot_p:>9.3f}"
    )
    geomean = math.exp(statistics.fmean(math.log(x) for x in ratios))
    wins = sum(1 for x in ratios if x < 1)
    print(
        f"comparable {len(ratios)}  median cand/par {statistics.median(ratios):.3f}  geomean cand/par {geomean:.3f}  "
        f"candidate faster on {wins} of {len(ratios)}"
    )
