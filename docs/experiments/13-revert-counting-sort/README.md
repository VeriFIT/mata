---
id: EXP-13
title: Replace the per-slice comparison sort of Delta::reverted() with a symbol-bucket counting sort
status: rejected
date: 2026-12-12
base: e66123539be9 (nft-word-search-limit, on devel 9d7de69d9b24)
related: ["#751", "#811", "PR #913"]
tags: [delta, revert, performance, sorting]
---

# EXP-13: A symbol-bucket counting sort inside `Delta::reverted()`

## Question

`Delta::reverted()` (PR #913, which closed the revert part of #751) scatters `(symbol, source)` pairs into a CSR by
target and then calls `std::sort` on every target's slice to group the pairs by symbol. Would a true counting sort
over the symbols — bucket each target's edges by symbol with exact offsets, so no comparison sort is needed — be
faster still?

## What was tried

One patch against `e66123539be9` in [`candidate.patch`](candidate.patch). The distinct symbols of the delta index a
`(symbol, state)` count table; a prefix sum over each target's symbols gives exact run offsets inside the target's
CSR slice; the scatter then fills each symbol's run directly, sources ascending within a run, and only duplicates
have to be removed afterwards. A per-target list of its occupied symbols keeps the work proportional to the number
of (target, symbol) pairs. The comparison sort disappears entirely.

## Method

[`tools/revert.cc`](tools/revert.cc) loads each automaton with `builder::parse_from_mata()` (the same reader and
mintermization as `tests-integration`), reverts it repeatedly and prints the mean time and a digest of the result;
it also builds the seeded random 200k-state, 1M-transition NFA of the #751 issue at 4, 20 and 200 symbols. The base
and candidate `libmata.a` are linked against the same object file and mimalloc, run alternately six times on one
CPU under `scripts/cpu_slots.py`; raw rows in [`tools/revert-ab.tsv`](tools/revert-ab.tsv).

## Results

Every digest matches, so the counting sort is correct — and slower everywhere:

| input                          | states | transitions |    base | candidate |   speedup |
| ------------------------------ | -----: | ----------: | ------: | --------: | --------: |
| `b-armc-incl-easy/aut1`        |   3765 |       18865 | 0.83 ms |   1.31 ms |      0.63 |
| `b-armc-incl-easy/aut2`        |    434 |        2987 |   80 µs |    143 µs |      0.57 |
| `b-hand-made-easy/aut1`        |   2005 |        4015 |  134 µs |    239 µs |      0.56 |
| four `b-param-harder` automata |    107 |         174 |  6.1 µs |   13.6 µs | 0.43–0.47 |
| random, 4 symbols              | 200000 |      999997 | 75.9 ms |  126.9 ms |      0.59 |
| random, 20 symbols             | 200000 |      999999 | 78.6 ms |  221.6 ms |      0.35 |
| random, 200 symbols            | 200000 |     1000000 | 76.7 ms |  883.2 ms |     0.088 |

Geometric mean over all rows: 0.42.

The counting sort pays for three things the comparison sort does not: collecting and binary-searching the distinct
symbols, a `(symbol, state)` count table and an equally large cursor table, and a per-target vector of occupied
symbols. At 200 symbols and 200k states those tables are 40M `size_t` entries (320 MB each), so the wide-alphabet
case collapses; even at four symbols the extra passes and allocations cost more than the slice sorts save.

## Reproducing

Build `libmata` at the base commit and after applying `candidate.patch`, compile `tools/revert.cc` once against the
base headers and link it against each library (with the same mimalloc as the test binary), then alternate the two
binaries over the inputs. `tools/revert-ab.tsv` holds the raw rows of the measured run; each row is
`variant name states transitions digest nanoseconds`.

## Conclusion

Keep the per-slice `std::sort`. The #751/#913 scheme already gets its speed from building the result in one CSR
pass instead of one sorted `Delta::add` per transition; replacing the remaining comparison sort with an exact
bucket layout costs more in tables and passes than it saves in comparisons, on every corpus shape tried. Revisit
only with a layout whose per-target symbol bookkeeping is not proportional to `|Σ| × |Q|` — for example one that
sorts a single flat `(target, symbol, source)` array by a packed key — and measure the wide-alphabet case first.
