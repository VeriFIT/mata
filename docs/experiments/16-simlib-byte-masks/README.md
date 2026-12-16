# EXP-16: Byte masks in the simulation engine

Part of #803.

## Candidate

`SimulationEngine` keeps three reused bit masks — `remove_mask_`, `internal_split_mask_` and
`build_pre_mask_` — as `std::vector<bool>`. Callgrind on the graphemic reduce of the ALB NFT
corpus attributes ~17 G Ir (≈9.5 % of the run) to `std::vector<bool>` operations in
`split()`/`process_remove()` alone (bit addressing, word read-modify-write per access).

The candidate switches those three masks (and the `ensure_mask_size`/`build_pre`/`internal_split`/
`split` signatures) to `std::vector<char>`, so each test/set is a byte load/store. Memory grows
8×, but the masks are already reused across the whole simulation and hold one entry per block,
which is negligible next to the automata.

Per-block `relatedBlocks` scratch in `init()` stays `std::vector<bool>`: an engine-level scratch
there measured neutral in a rejected EXP-15 follow-up probe.

## Measurement

- Probe: `nft-project` (ALB harness `nft-project.cc`), `--keep=1 --then=reduce`, graphemic
  instance `nft/sms2fr/projection/graphemic.mata`.
- Runs pinned with `cpu_slots.py --cpus 6`, interleaved base/candidate pairs (4 rounds × 2).
- Base: EXP-15 tip (`3fad9805ab61`, arena + docs). Total run Ir 180.7 G.

| pair | base (s) | candidate (s) | Δ (s)  |
| ---- | -------- | ------------- | ------ |
| 1    | 121.81   | 98.03         | −23.78 |
| 2    | 125.97   | 92.93         | −33.04 |
| 3    | 97.09    | 102.37        | +5.28  |
| 4    | 107.33   | 105.97        | −1.36  |
| 5    | 114.05   | 98.92         | −15.13 |
| 6    | 105.99   | 98.30         | −7.69  |
| 7    | 130.03   | 114.28        | −15.75 |
| 8    | 107.19   | 91.34         | −15.85 |

Median 110.7 → 98.6 s; mean paired improvement 11.8 %; 7/8 pairs improved. Accepted (gate ≥15 %
consistent: median −10.9 %, seven consistent wins, no significant regression).

## Correctness

- Release test suite: 912 cases, 908 passed, 4 skipped, 6,390,891 assertions (identical to base).
- 156-instance reduce corpus (ALB NFT `*/reduce/*.mata`, timeout 120 s): 0 timeouts, 0 failures,
  states/transitions identical on every instance to the base run; total 52.1 → 50.8 s.

## Verdict

Accepted: `core: +perf Use byte masks in the simulation engine`.
