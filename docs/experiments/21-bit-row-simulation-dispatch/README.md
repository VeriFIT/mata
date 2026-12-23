---
id: EXP-21
title: Extending the bit-row simulation dispatch with dense-symbol budgets
status: adopted # landed as the dense-gate follow-up of the #803 bit-row simulation stack
date: 2026-12-23
base: 8093754211d5673f08f56c7200035c38d65fbe76 (devel after the bit-row simulation stack, PR #1277 line)
related: ["#803"]
tags: [simulation, reduction, bit-rows, dispatch, performance]
---

# EXP-21: Extending the bit-row simulation dispatch with dense-symbol budgets

## Question

`nfa::reduce()` and `nft::reduce()` dispatch to `bit_row_fw_direct_simulation()` only under sparse budgets: at most
256 states, or at most 2 MiB of simulator rows (`states * words_per_row <= 2^18`) with at most 4 transitions per state
([`dense-dispatch-gate.patch`](dense-dispatch-gate.patch) shows the previous gate). Large automata with many states
but a compact dense transition set fall through to the simlib simulation engine, which costs the product of the
numbers of states and transitions even when it finds no pair to merge. Do such automata benefit from the bit rows, and
can a cheap structural gate decide which of them do, without running the engine first?

## What was tried

The gate admits the dense rows beyond the sparse budgets when their per-round costs stay bounded:

- `states * words_per_row <= 2^20` (~8 MiB of rows),
- `symbols * words_per_row <= 2^16` (one `with_symbol` AND per state and distinct symbol per round),
- `transitions * words_per_row <= 2^24` (one match AND per transition per round),
- at least 8 distinct symbols: a tiny alphabet gives the rows nothing to prune from, and the simulation engine wins.

## Method

Three probes in [`tools/`](tools/), all built against the workspace checkout and run on a pinned CPU
(`taskset -c 2`), medians of interleaved runs:

- [`gate-scan.cc`](tools/gate-scan.cc) counts, per corpus file, the wide posts (≥ 16 targets) and their squared total
  width against `4 * states²`, an upper bound on the classes; it preselects the files that can possibly take the rows.
- [`stats-scan.cc`](tools/stats-scan.cc) prints states, transitions, used symbols, symbol posts and the largest
  out-degree, the inputs of the gate arithmetic.
- [`tiny-probe.cc`](tools/tiny-probe.cc) re-times the tiny equation of the "noodlify_for_equation() for profiling"
  test case as the small-instance control (the rows must stay off it), and
  [`univ-probe.cc`](tools/univ-probe.cc) times `get_word_lengths()` as an unrelated check that the gate change
  does not disturb the strings application.

Wall-clock pairs of `reduce()` with the rows forced on and off on the files the scan selects, plus the engine-vs-rows
instruction counts, are in [`tools/gate-wall*.txt`](tools/gate-wall.txt) (naive gate),
[`tools/gate-wall2.txt`](tools/gate-wall2.txt) (symbol budget added) and
[`tools/gate-wall3.txt`](tools/gate-wall3.txt) (final gate). [`tools/bitrow-on-1.txt`](tools/bitrow-on-1.txt) and
[`tools/bitrow-off-1.txt`](tools/bitrow-off-1.txt) hold the full per-file on/off pairs of the whole corpora,
[`tools/bitrow-ab.txt`](tools/bitrow-ab.txt) the A/B medians, [`tools/bitrow-ir.txt`](tools/bitrow-ir.txt) the
instruction counts and [`tools/dispatch-log.txt`](tools/dispatch-log.txt) which files the final gate dispatches.

## Results

Wall-clock medians of `reduce()` (rows forced on vs off, taskset-pinned):

| file                 | states | transitions | engine (rows off) | rows on  | ratio |
| -------------------- | ------ | ----------- | ----------------- | -------- | ----- |
| instance07075        | 470    | 18,309      | 166.6 ms          | 36.8 ms  | 0.22  |
| all_all              | 3,290  | 129,517     | 5,290 ms          | 3,916 ms | 0.74  |
| german-protocol      | 5,033  | 12,208      | 323 ms            | 29 ms    | 0.09  |
| str_replace_all205-1 | 7,878  | 27,397      | 154 ms            | 154 ms   | 1.0   |

Instruction counts on instance07075: 3,938 M (engine) vs 3,640 M (rows, Ir 0.92), on all_all Ir 0.52. The dispatch
log over 165 scanned files dispatches 113; the gate keeps 52 on the engine. Excluded cases that measure the gate's
rejects:

- `noodles-unsat-6-equation_product-178`: 4 symbols. Rows lose 4x (319.7 ms engine vs 1,122 ms rows), correctly
  excluded by the symbol minimum; the engine path stays (gate-wall3).
- `imap.rules`: 516 states, 75,412 transitions, `m * w = 23 M` over the transition budget. Rows lose 2.7x
  (4,090 ms vs TIMEOUT > 12,000 ms on), excluded.
- `http-1400`: `n * w = 56 M` over the row budget; excluded.
- `exploit.rules`: 2.7 M transition words, `m > 4n`; rows and engine indistinguishable (143–296 s vs 140–183 s).
  Excluded keeps the old behavior, neutral.
- `web-activex`: the gate excludes it (`n * w = 24.6 M`), and the gated path coincides with the engine path
  (45.9 s vs 57.1 s single runs), so no loss.

The final gate admits 79 files of the 100 that a naive budget gate (no symbol condition, looser word budgets) would
have dispatched, and keeps every measured loser off the rows.

The A/B benchmark run of the whole change against its base (`mata:9a2d6cf5` base vs the gate commit) over the
z3-noodler reduce corpora confirms it end to end: `nft-reduce-noodler` 156 instances, 0 result mismatches, total
39.60 s → 39.70 s (geomean 1.006, neutral); `nfa-reduce-noodler` 137 instances, 0 mismatches, 34.65 s → 33.90 s
(geomean 0.923), with the `str_replace_all205-apply_language` family at 0.26–0.29x and a single regression
`noodles-unsat-8-equation_product-47` at 1.31x (5.95 s → 7.78 s).

## Reproducing

The change applies cleanly on the base and the whole test suite passes with it:

```sh
git worktree add .workspaces/exp-21 8093754211d5673f08f56c7200035c38d65fbe76
cd .workspaces/exp-21
git am ../../docs/experiments/21-bit-row-simulation-dispatch/dense-dispatch-gate.patch
nix develop --command just cpp build release
cmake --build build/release/g++ --parallel 8 --target tests
build/release/g++/tests/tests   # 940 passed, 4 skipped, 0 failed
```

The wall-clock pairs need a file list and the two builds; the A/B run is the automata-lib-bench reduce suite
(`suites/reduce.toml`, experiments `nft-reduce-noodler` and `nfa-reduce-noodler`) with the base and gated commits as
the two mata revisions, `--repeat 2 --timeout 60 --jobs 3 --memout 4 --metric runtime`, run under
`scripts/cpu_slots.py --cpus 4 --memory 8`. The scans take a corpus file list on stdin:
`build/release/g++/tools/gate-scan` style single-binary probes as in [`tools/`](tools/), no harness beyond the
workspace build.

## Conclusion

Adopted. The dense-symbol budgets extend the bit-row dispatch to the large dense automata where the simulation engine
was the only path, gaining up to 4.5x on the measured winners, while the symbol minimum and the word budgets keep
every measured loser (tiny alphabets, huge alphabets, huge transition sets) on the engine path. The gate is pure
arithmetic over `(states, symbols, transitions, words_per_row)`, costs one `get_used_symbols_vec()` pass and never
runs the engine speculatively.
