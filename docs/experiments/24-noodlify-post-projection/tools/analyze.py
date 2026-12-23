import collections
import csv
import math
import sys

with open(sys.argv[1]) as f:
    rows = list(csv.DictReader(f, delimiter=";"))
T = float(sys.argv[2])
best = collections.defaultdict(dict)
res = collections.defaultdict(lambda: collections.defaultdict(set))
for r in rows:
    ok = r["result"] in ("sat", "unsat")
    t = float(r["seconds"]) if ok else 2 * T
    b = best[r["name"]]
    b[r["bin"]] = min(b.get(r["bin"], 1e9), t)
    res[r["name"]][r["bin"]].add(r["result"])
bins = sorted({r["bin"] for r in rows})
if len(bins) != 2:
    raise SystemExit(f"expected two distinct binaries, got {len(bins)}: {', '.join(bins)}")
A, B = bins
dis = [n for n in res if {"sat", "unsat"} <= (res[n][A] | res[n][B])]
print("answer disagreements", len(dis), dis[:5])
for b in bins:
    print(
        b,
        "solved",
        sum(v[b] < 2 * T for v in best.values()),
        "PAR-2",
        round(sum(v[b] for v in best.values()), 1),
    )
both = [(v[A], v[B]) for v in best.values() if v[A] < 2 * T and v[B] < 2 * T]
if both:
    g = math.exp(sum(math.log(max(b, 0.01) / max(a, 0.01)) for a, b in both) / len(both))
    print(
        f"both solved {len(both)}, geomean {B}/{A} {g:.3f}, sum {sum(a for a, _ in both):.1f} -> {sum(b for _, b in both):.1f}"
    )
else:
    print("both solved 0, geomean undefined")
gain = [(n, v[A], v[B]) for n, v in best.items() if (v[A] < 2 * T) != (v[B] < 2 * T)]
print("solved by only one:", gain)
big = sorted(
    (
        (v[B] / max(v[A], 0.01), n, v[A], v[B])
        for n, v in best.items()
        if v[A] < 2 * T and v[B] < 2 * T and max(v[A], v[B]) > 0.5
    )
)
print("best", [(round(x, 2), n.split("/")[-2:], a, b) for x, n, a, b in big[:4]])
print("worst", [(round(x, 2), n.split("/")[-2:], a, b) for x, n, a, b in big[-4:]])
