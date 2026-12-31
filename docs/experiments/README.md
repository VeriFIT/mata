# Experiments

Records of experiments, mostly performance and design ideas, that did not make it into the code. They exist so that
nobody spends a week repeating an experiment that has already been run, and so that the conditions under which an
idea becomes worth revisiting are written down.

Records from before the Rust crates name C++ sources that are gone.

Before starting a performance or design change, check here whether it has been tried. Smaller ideas without a record of
their own are in [ideas.tsv](ideas.tsv), one row each with the measured result and the reason, e.g.
`grep -iE 'bitmap|bit.?row' docs/experiments/ideas.tsv`. Their ratios are candidate / base time, on the code of
November and December 2026.

## Index

| id                                      | title                                                | status            |
| --------------------------------------- | ---------------------------------------------------- | ----------------- |
| [EXP-1](1-ordvector-flat-set/README.md) | Replace `OrdVector` with `std::flat_set`             | rejected          |
| [EXP-1](1-ordvector-flat-set/README.md) | Change `OrdVector` merge, search, and storage        | rejected          |
| [EXP-2](2-nft-bdd-automata/README.md)   | Use NFT levels as BDDs on automaton transitions      | rejected          |
| [EXP-3][exp-3]                          | Adaptive merging and universality through inclusion  | rejected          |
| [EXP-4][exp-4]                          | Index residual-after subset candidates               | rejected          |
| [EXP-5][exp-5]                          | Shared SCC-based epsilon closure                     | rejected          |
| [EXP-6][exp-6]                          | Scan for already-contained OrdVector ranges          | rejected          |
| [EXP-7][exp-7]                          | Build composition posts by appending and sorting     | rejected          |
| [EXP-8][exp-8]                          | NFT quotient renaming with a state-indexed vector    | rejected          |
| [EXP-9][exp-9]                          | Lazy and early-exit backtracking in ARMC             | rejected          |
| [EXP-10][exp-10]                        | Linear search in small sorted vectors                | rejected          |
| [EXP-11][exp-11]                        | Fuse ordered interval-post construction checks       | rejected          |
| [EXP-12][exp-12]                        | Fused NFA complement via classical determinization   | rejected          |
| [EXP-13][exp-13]                        | Counting-sort reverted edges by symbol               | rejected          |
| [EXP-14][exp-14]                        | Fast post-synchronization keying                     | rejected          |
| [EXP-15][exp-15]                        | Arena for simlib Block allocations                   | accepted          |
| [EXP-16][exp-16]                        | Byte masks in the simulation engine                  | accepted          |
| [EXP-17][exp-17]                        | Flat hash tables for subset-construction macrostates | partially adopted |
| [EXP-18][exp-18]                        | Flat maps for residual reduction and NFT composition | rejected          |
| [EXP-19][exp-19]                        | Automatic minimization in chain composition          | rejected          |
| [EXP-20][exp-20]                        | Delimiter order choices and normalization            | rejected          |
| [EXP-21][exp-21]                        | Bit-row simulation dispatch with dense budgets       | adopted           |
| [EXP-22][exp-22]                        | Fused construction of both noodlify projections      | rejected          |
| [EXP-23][exp-23]                        | Forward bisimulation as the NFT reduce pre-merge     | rejected          |
| [EXP-24][exp-24]                        | Epsilon removal, image emptiness and cache hashing   | rejected          |
| [EXP-25][exp-25]                        | Bit-row simulation on real woorpje segments          | rejected          |
| [EXP-26][exp-26]                        | Skip useless states in transducer noodlification     | rejected          |

[exp-3]: 3-antichain-iterator-universality/README.md
[exp-4]: 4-residual-after-subset-index/README.md
[exp-5]: 5-shared-closure-helper/README.md
[exp-6]: 6-ordvector-subset-guard/README.md
[exp-7]: 7-composition-posts-sorting/README.md
[exp-8]: 8-nft-quotient-vector-map/README.md
[exp-9]: 9-armc-lazy-backtracking/README.md
[exp-10]: 10-linear-small-search/README.md
[exp-11]: 11-interval-post-ordered-build/README.md
[exp-12]: 12-fused-determinize-complement/README.md
[exp-13]: 13-revert-counting-sort/README.md
[exp-14]: 14-fast-compose-post-sync-key/README.md
[exp-15]: 15-simlib-block-arena/README.md
[exp-16]: 16-simlib-byte-masks/README.md
[exp-17]: 17-subset-construction-flat-tables/README.md
[exp-18]: 18-residual-and-composition-flat-maps/README.md
[exp-19]: 19-chain-auto-variants/README.md
[exp-20]: 20-delimiter-normalization/README.md
[exp-21]: 21-bit-row-simulation-dispatch/README.md
[exp-22]: 22-noodlify-projection-fusion/README.md
[exp-23]: 23-nft-bisimulation-premerge/README.md
[exp-24]: 24-noodlify-post-projection/README.md
[exp-25]: 25-sparse-bitrow-replay/README.md
[exp-26]: 26-transducer-product-pruning/README.md

## Adding a record

- Take the next free number `N` and a short slug: `N-slug.md`. Refer to the record as `EXP-N` in commits, issues and
  code comments.
- Start with a single file. When the record needs extra material (patches, scripts, full result tables), make it a
  directory `N-slug/` with the record in `README.md` and the material next to it.
- Keep the code that was tried as `git format-patch` output against the recorded base commit, so it stays
  reproducible after the experiment branches are deleted.
- Commit summaries, scripts and small inputs only. Raw measurements are not kept in the repository or referenced from
  it; instead, the record says how to regenerate them (the Reproducing section).
- Discussion belongs to an issue or a GitHub Discussion; link it from the front matter.
- Add the record to the index above. An idea that was rejected quickly only needs a row in `ideas.tsv`.

## Template

```markdown
---
id: EXP-N
title: One line
status: rejected # rejected | inconclusive | superseded | partially adopted (link the PR)
date: YYYY-MM-DD
base: <commit> (<branch>)
related: [] # quoted issues and PRs, e.g. ["#123", "PR #456"]: an unquoted # starts a YAML comment
discussion: # optional link
tags: []
---

# EXP-N: Title

## Question

## What was tried

## Method

## Results

## Reproducing

Commands to rebuild the variants and regenerate the raw measurements behind the results.

## Conclusion

Why it did not land, and what would make it worth revisiting.

## Side findings
```
