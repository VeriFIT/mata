---
id: EXP-20
title: Structural choices and cheaper normalization for equation delimiters
status: rejected
date: 2026-12-23
base: 2889acf79ad4fb2413f6c963467f985bc5a0ea7e (strings-delimiter-order-choice)
related: ["PR #1283", "PR #1294"]
tags: [noodlification, delimiters, normalization, reduction, performance]
---

# EXP-20: Structural choices and cheaper normalization for equation delimiters

## Question

PR #1283 orders adjacent delimiters in equation products. PR #1294 chooses among the left-first,
right-first, and unordered products by counting delimiter chains. Can per-position ordering, a cheaper third
candidate, cheaper shifting, or duplicate suppression improve the solver further?

## What was tried

- [`per-level.patch`](per-level.patch): flip the order independently for each delimiter row and column, using
  repeated forward reduction and delimiter-chain counts. The row/column version reduces noodles substantially on
  product dumps, but evaluating every flip costs another reduction.
- [`near-tie-gate.patch`](near-tie-gate.patch): skip the unordered reduction when the ordered counts differ by more
  than a factor of two.
- [`exact-tie-gate.patch`](exact-tie-gate.patch): skip the unordered reduction whenever the ordered counts differ.
- [`shifting-specializations.patch`](shifting-specializations.patch): specialize two-marker rank lookup, use a
  two-target swap, and construct interval posts with ordered `append()` rather than the generic builder.
- [`counter-boolvector.patch`](counter-boolvector.patch): replace three `std::vector<char>` membership arrays in
  delimiter-chain counting with `BoolVector`.
- [`pre-reduction-gate.patch`](pre-reduction-gate.patch): use the pre-reduction chain-count winner immediately only
  when it is at least twice as good as the next candidate; otherwise retain the full comparison.
- [`no-adjacent-fast-path.patch`](no-adjacent-fast-path.patch): skip shifting when no adjacent delimiters exist.
- [`noodler-smallest.patch`](noodler-smallest.patch) and [`noodler-largest.patch`](noodler-largest.patch): use the
  existing lazy enumerator's smallest-first or largest-first noodle order in Noodler.
- [`noodler-largest-over-8.patch`](noodler-largest-over-8.patch) and
  [`noodler-largest-over-16.patch`](noodler-largest-over-16.patch): use largest-first only when the equation has more
  than 8 (or 16) side automata, keeping the forward order on small equations.
- [`noodler-shuffle.patch`](noodler-shuffle.patch): shuffle the noodles with a fixed-seed `std::mt19937` before
  Noodler processes them, to test whether any order other than the default helps.
- [`full-noodle-subsumption.patch`](full-noodle-subsumption.patch): in `merge_noodles`, drop a noodle when every one
  of its segments is included in the corresponding segment of another noodle, even when they differ in several
  positions. Groups above 64 noodles keep the per-position merge.

Bidirectional reduction was also evaluated by changing the Noodler parameter from `forward` to `bidirectional`
without changing Mata. It lost all four kaluza instances gained by #1294, so no Mata patch was kept for it.

## Method

[`tools/perstate.cc`](tools/perstate.cc) evaluates per-state and per-row/column delimiter orders on dumped equation
products. Its `ROWS=1` mode measures the row/column search; its default mode measures greedy per-state flips. The
22 input products come from nfa-bench's `z3-noodler-reduce` corpus, selecting `*equation_product*.mata` files that
contain both `4294967294` and `<eps>`.

[`tools/normalize.cc`](tools/normalize.cc) runs the PR's internal normalization on each product, either printing the
result or timing it for 35 ms per batch. Compile it once with `IMPL_FILE="noodlification.cc"` and once with
`IMPL_FILE="noodlification-intv.cc"` and `-DINTERVAL`, against each build's headers, source directory and
`libmata.a`. The exact command is:

```sh
g++ -O3 -DNDEBUG -std=gnu++23 -Iinclude -Ibuild/rel/include -I3rdparty/simlib/include \
  -Isrc/applications/strings -DIMPL_FILE='"noodlification.cc"' tools/normalize.cc build/rel/src/libmata.a \
  -o normalize-explicit
# Replace IMPL_FILE by "noodlification-intv.cc" and add -DINTERVAL for the interval probe.
```

[`tools/noodle-diff.cc`](tools/noodle-diff.cc) prints every noodle, including its segment automata and counters.
It is compared byte-for-byte on the three feasible small kaluza products. Larger products are not used as an exact
output oracle when enumeration exceeds 30 s. [`tools/merge-probe.cc`](tools/merge-probe.cc) prints the noodle count
and noodlification time of one product for the ordering and merging variants listed in its header; it measured the
full-noodle subsumption on seven products, linked once against the base and once against the patched `libmata.a`.

For the solver, Noodler was built from the same private Noodler tree against the PR base and each candidate Mata
workspace. [`tools/ab.py`](tools/ab.py) runs 188 instances (115 with changed noodles and 73 controls), three
alternating repetitions, 60 s per instance and an 8 GiB address-space limit, one pinned CPU per worker. The analyzer
uses the best of three runs per instance and PAR-2 for unfinished instances. There were no sat/unsat disagreements.

## Results

| Variant                      | Product/normalization result                                                                 | Solver result                                              |
| ---------------------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| Per-row/column order         | Fewer noodles on dumps: kaluza 0.945, str_small_rw 0.38–0.72, pyex 0.73–0.87 of best uniform | 85 → 85 solved; PAR-2 3956.7 → 3954.5 s; geomean 0.987     |
| Near-tie gate (2×)           | Normalization 3.998 → 3.228 s                                                                | 85 → 85; PAR-2 4009.3 → 4008.3 s; geomean 0.999            |
| Exact-tie gate               | Normalization 5.152 → 3.646 s                                                                | 85 → 85; PAR-2 3949.1 → 3945.1 s; geomean 0.992            |
| Shifting specializations     | Exact output; end-to-end effect neutral or slower                                            | Not advanced: isolated gains did not survive normalization |
| `BoolVector` counter storage | Normalization 4.288 → 4.136 s; counter is only 1.79% of normalization                        | Not advanced: too small to justify a solver run            |
| Bidirectional reduction      | About 10% fewer kaluza noodles                                                               | 85 → 81 solved; PAR-2 3988 → 4476 s; geomean 1.049         |
| Pre-reduction selection gate | Pre-counts choose the same winner on all 22 dumps; normalization 3.810 → 3.428 s             | 85 → 85; PAR-2 3928.1 → 3927.0 s; geomean 1.001            |
| No-adjacency fast path       | Canonical noodles preserved; normalization 4.278 → 4.241 s                                   | Not advanced: 0.85% is below the useful effect threshold   |
| Smallest noodle first        | No answer disagreements                                                                      | 85 → 81 solved; PAR-2 3956.1 → 4471.5 s; geomean 1.058     |
| Largest noodle first         | No answer disagreements                                                                      | 85 → 68 solved; PAR-2 3948.4 → 6123.7 s; geomean 1.386     |
| Largest-first above 8        | No answer disagreements                                                                      | 85 → 78 solved; PAR-2 3926.0 → 4989.7 s; geomean 1.496     |
| Largest-first above 16       | No answer disagreements                                                                      | 85 → 79 solved; PAR-2 3914.4 → 4861.4 s; geomean 1.435     |
| Shuffled noodles (seed 0)    | No answer disagreements                                                                      | Stopped after 37 instances: 32 → 21 solved; geomean 4.342  |
| Full-noodle subsumption      | Same noodle counts on all six finishing products; noodlification up to 5.9× slower           | Not advanced: no noodle removed                            |

Directly selecting the pre-reduction winner without a margin is not safe: one explicit/interval twin case produced 60
versus 43 noodles. The archived gate therefore retains the full comparison for margins below 2×. In the explicit
version, as measured, `lhs_first` is still reduced before the gate, so its count there is post-reduction while the other
two are not; the interval version compares three unreduced counts. Largest-first helped pyex and str_small_rw but was
catastrophic on kaluza; there is no general-purpose order change here. Restricting it to equations with more than 8
side automata lost seven instances (six kaluza, one woorpje); with more than 16 it lost six, all kaluza. Neither
variant solved a new instance. A fixed-seed shuffle lost 11 of the first 30 kaluza instances, which confirms that the
default order is well suited to kaluza rather than accidentally good.

Full-noodle subsumption passed all 79,508 focused assertions. It was run on seven products: four kaluza and three
str_small_rw, one of which exceeded 60 s with both builds. On the six finishing products it removed no noodle that the
per-position merge kept. Its pairwise inclusion checks raised noodlification on the small kaluza products from
0.31–0.78 ms to 0.43–2.85 ms (single runs). Times on the two larger products were within run-to-run noise.

A separate unconditional noodle-key deduplication emitted identical noodles on all measured larger products. It
added hashing overhead and was rejected; duplicates observed on three small products did not justify the cost.

The exact-tie and near-tie gates passed all 80,440 focused assertions and the full release suite (940 passed, four
skipped, 6,781,828 assertions). The exact-tie gate also produced byte-identical noodles on the three feasible small
products. The solver results, not those microbenchmarks, decide acceptance.

## Where the solver time goes

To check whether any delimiter-side change could still matter, eight of the 30 active instances that time out with
#1294 were profiled with a flat `perf record` (20 s, PR binary). The Mata share counts symbols in the `mata::`
namespace; the delimiter share counts symbols naming delimiter ordering, chain counting or noodlification.

| Instance              | Family       | Mata   | Delimiter | Dominant cost                         |
| --------------------- | ------------ | ------ | --------- | ------------------------------------- |
| 10483                 | kaluza       | 2.77%  | 0.03%     | Z3 term rewriting and AST management  |
| 3019                  | kaluza       | 1.75%  | 0.00%     | Z3 term rewriting and AST management  |
| 4504                  | kaluza       | 1.64%  | 0.02%     | Z3 term rewriting and AST management  |
| 7adf4237…             | pyex         | 0.78%  | 0.00%     | Z3 term rewriting and AST management  |
| str-pred-small-rw_142 | str_small_rw | 5.10%  | 1.41%     | Noodler `substitute_vars`, allocation |
| str-term-small-rw_191 | str_small_rw | 4.83%  | 1.78%     | Noodler `substitute_vars`, allocation |
| 05_track_91           | woorpje      | 14.79% | 0.70%     | Noodler `substitute_vars`, allocation |
| quad-length-035-3-2   | kepler       | 10.79% | 1.15%     | Noodler `substitute_vars`, allocation |

Delimiter ordering, shifting and normalization take at most 1.78% of these runs. Making them free could not turn
these timeouts into solved instances.

## Reproducing

Apply the selected patch to the recorded base and build release `libmata.a`. Build the normalization probe against
that tree and against the unpatched base. Interleave their invocations on one CPU:

```sh
export EXP=$PWD/docs/experiments/20-delimiter-normalization
export BENCH=/path/to/smt-bench/bench
export OUT=$PWD/.tmp/exp20
mkdir -p "$OUT"
cd <automata-lib-bench>
python3 scripts/cpu_slots.py --cpus 1 --memory 4 -- bash -c '
  mapfile -t products < /path/to/both.txt
  for round in {1..4}; do
    for variant in base new new base; do
      taskset -c "$ALB_CPUS" "$OUT/normalize-explicit-$variant" time "${products[@]}"
    done
  done'
```

Build Noodler with `-DFETCHCONTENT_SOURCE_DIR_MATA=/absolute/path/to/the/base-or-candidate-mata-workspace`, copy
each solver to `$OUT/z3-off` and `$OUT/z3-on`, and run its test binary with `NOODLER_E2E_Z3` pointing at the built
solver. Then, still in `<automata-lib-bench>` with the variables above (`ab.py` takes its CPUs from `ALB_CPUS`, which
only `cpu_slots.py` sets):

```sh
python3 scripts/cpu_slots.py --cpus 1 --memory 8 -- \
  python3 "$EXP/tools/ab.py" "$EXP/tools/ab-instances.csv" "$OUT/results.csv" 3 60
python3 "$EXP/tools/analyze.py" "$OUT/results.csv" 60
```

The archived CSV describes the same 188-instance corpus. `BENCH` supplies the corresponding SMT-LIB files;
`OUT/z3-off` and `OUT/z3-on` must exist. The driver does not contain machine-specific repository paths.

## Conclusion

Keep #1294 unchanged. The structural search can reduce noodles, but repeated reductions erase the benefit. Avoiding
one candidate reduction is measurable in a microbenchmark but has no resolved solver effect. The counter and shifting
micro-optimizations are too small or lose in end-to-end normalization. Every alternative noodle order lost kaluza
instances, and broader subsumption removes nothing. The remaining timeouts spend their time in Z3 rewriting or in
Noodler's substitution, not in delimiter handling. Revisit only with a new structural idea that changes which noodles
exist, not their order or the cost of producing them.
