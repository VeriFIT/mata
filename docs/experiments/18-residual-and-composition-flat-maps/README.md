---
id: EXP-18
title: Flat hash tables for residual reduction and NFT composition maps
status: rejected
date: 2026-12-19
base: 2c01d616ba1285bc803adae9f0a0ce35421854fd (devel)
related: []
tags: [residual-reduction, composition, hash-tables, performance]
---

# EXP-18: Flat hash tables for residual reduction and NFT composition maps

## Question

Do the remaining `std::unordered_map`s of residual reduction and NFT composition benefit from the flat table used
by the subset constructions in EXP-17?

## What was tried

[`residual.patch`](residual.patch) replaces the active and covered maps of `reduce_residual_with()` with
`SubsetMap`. Erasure is by index and rebuilds the flat index; traversal uses indexes rather than iterators invalidated
by vector erasure. `reduce_residual_after()` already reads the public `SubsetMap`.

[`composition.patch`](composition.patch) replaces the two `std::vector<State>`-keyed maps of NFT composition with
`utils::InternTable`. The combined change was also decomposed into flat-post-only (`a346d8612ddc`) and
round-end-only (`7e2d5bd60e97`) candidates. The combined candidate is `07bac3946df6`.

## Results

Residual-with: 135 z3-noodler-reduce inputs. Candidate/base geometric mean **0.955**, unchanged-control geometric
mean **1.016**. Results were language-equivalent to their inputs, but the insertion-order traversal changes which
transitions are generated. Three inputs differed structurally from the node-map result; the slowest took **4.05 s**
against **0.599 s**. This is not a drop-in performance change. Residual-after (132 inputs): **1.006**, control
**0.997**. Both algorithms leave the node maps in place.

NFT composition: 6,132 main-corpus files and three trmorph files, 12,260 completed mode jobs in each of the combined
and isolated runs. Every run matched the semantic checksum. Median candidate/base ratios: combined **0.99809**,
flat-only **0.99955**, round-only **0.99760**, control **1.00066–1.00072**. The control geomean was **1.0159–1.0171**.
Five serial rotations on trmorph `composition/sequence/analyzer.mata` gave the following variant/control ratios:

| variant    | RepeatSymbol | NoJump |
| ---------- | -----------: | -----: |
| combined   |       1.0475 | 0.9889 |
| flat-only  |       1.0212 | 0.9823 |
| round-only |       1.0234 | 0.9922 |
| base, A/A  |       1.0391 | 1.1029 |

The large parallel-run trmorph improvements did not survive serial measurement. Neither map is worth changing.

## Reproducing

Build libmata.a at the recorded base and at a candidate. Apply [`residual.patch`](residual.patch) or
[`composition.patch`](composition.patch) to the base. Link [`residual.cc`](residual.cc) against both archives and
run [`residual_ab.py`](residual_ab.py) with the z3-noodler-reduce corpus. The script expects `residual-jobs.json`
from a 10-second baseline screen and writes exact result comparisons to `residual-timing.jsonl`.

For composition, use the archived `compose_ab.py` and `ops.cc` harness from the previous experiment, with the
`libmata-{base,candidate,flat,round,control}.a` archives. `compose_ab.py discover` enumerates the main corpus;
`time` performs the rotated A/B/control run, and `analyze` summarizes it. Raw results are intentionally not stored
in this record.
