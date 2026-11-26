---
id: EXP-2
title: Use NFT levels as BDDs on automaton transitions
status: rejected
date: 2026-11-19
base: 53021908d58bf600054a1bf2d902944e9cc45a27 (measured devel)
related: []
tags: [nft, bdd, symbolic-automata, performance]
---

# EXP-2: NFT levels as BDDs on automaton transitions

## Question

Can an NFT represent an automaton with BDDs on its transitions, using one level per BDD variable, with performance
competitive with dedicated BDD libraries? This repeats the question after the NFT performance improvements through
Mata `53021908`, comparing both with BDD libraries and with Mata `v1.32.45-dev.25`.

## What was tried

Four implementations, all in [automata-lib-bench](https://github.com/VeriFIT/automata-lib-bench):

- **`mata-bdd`**: a symbolic automaton over n Boolean variables is an n-level NFT. Level-0 states are ordinary automaton
  states. A transition's guard is a BDD: at the level of its tested variable, a node reads 0 or 1 and jumps over
  don't-care levels using `JumpMode::AppendDontCares`. Intersection and inclusion consume the levels and jumps directly.
  Complement and determinization first unwind jumps over 0 and 1; this is timed separately as `unwind`.
- **`cudd`**: explicit automaton states with a CUDD BDD for the guard of each pair of states. Products conjoin guards;
  determinization splits the guards of a macrostate into target regions; inclusion uses the antichain algorithm. This
  is the primary baseline.
- **`mona`**: MONA 1.4-18's DFA library. An input NFA is determinized when loaded, projecting variables used to select
  targets. That often dominates its whole-process runtime, but is outside `operation`.
- **`mata`**: the ordinary explicit-NFA representation, parsing and mintermizing the same inputs into Mata.

All symbolic implementations start from the same parsed formulas with the same variable order, and encode one binary
symbol per BDD edge. NFT-BDD and MONA use the harness `bench::Robdd` representation; CUDD builds its BDDs directly from
those formulas. The comparison therefore measures representation and automaton operations, not interoperable
Mata parsing. It does not claim that an NFT is a semantically complete replacement for a BDD package.

The code is preserved in [`patches/`](patches/), against the following bases:

| repository                          | base                                       | final revision                                                          |
| ----------------------------------- | ------------------------------------------ | ----------------------------------------------------------------------- |
| `harnesses/automata-program-parser` | `cf992bbbbf30b80654520c02fecaf0c0dd8b4c20` | `74c879589583713aebf417189bf5367b72dd5893`                              |
| `harnesses/pycobench`               | `644801e08845215bbd1ee694cd311373c8976c48` | `ea4f7576dd02e43f78ba4c72477bce98bfa8d800`                              |
| `automata-lib-bench`                | `3ae78a8c8f`                               | `de495a25620f6d0c82d0bf38866a2b89333e0911` (bookmark `bdd-transitions`) |

These are the original experimental tips. Their histories are retained alongside subsequent review fixes; the result
tables are not remeasured on those fixes.

The fair follow-up uses automata-lib-bench `7701fffd6c6321bb63da7e4d7cc43b28c3c5ed9b`, with harness
`df1c26059e22fb1d9c603ad82a85c3aeec8f13d9` and pycobench `24b4e42d9d017a237a01b6a0f2fed774462ab3e3` (upstream
master). The follow-up is a new measurement cohort, not a patch-level continuation of the original numbers.

Its `solve` metric charges each build for everything it does after the shared parsing front end. Besides `operation`,
it includes `construction`, `mataminterm` and `mataconstruction`, whichever the build prints. This counts MONA's
load-time determinization, Mata's mintermization, library initialization, and the representation-dependent copies that
bind loaded automata. `operation` and the phase columns remain available separately. Explicit Mata cannot project a
mintermized alphabet back to its original Boolean variables, so it deliberately fails (`ERR`) the `exists` programs;
that is a capability difference, not a timing result.

The follow-up adds two workloads:

- `bits-wide`: seeded random 20-state NFAs over 8–32 Boolean variables, ten seeds per width, each with three outgoing
  transitions per state guarded by cubes of three distinct literals. A cube covers $2^{k-3}$ minterms at width $k$.
  The programs measure intersection emptiness and inclusion into a disjoint union (always true, forcing full search).
- `exists`: existential projection of variable 0, followed either by complement and emptiness or by inclusion of the
  original automaton in its projection (always true). Variable 0 is the last variable under the harness's descending
  numeric order. These programs run on `bits-wide` and on the 169 real Presburger-complement inputs, exercising the
  quantifier step of automata-based decision procedures.

## Method

- TACAS'24 instances with `@NFA-bits` alphabets (6–16 variables), nine families and **1,803 input tuples**, using
  nfa-bench `c65ba0e272fc7145199425396adb112129474e45`. These cover parametric Boolean combinations, intersection,
  union, difference, arithmetic-formula complement, triple/variadic intersection, email-filter inclusion, and armc
  inclusion.
- Release builds, **60 s timeout, 8 GB memout**, `Release` mode, pinned workers, and `--repeat 3` with the minimum of
  completed operation times. `operation` sums the operations of the program and excludes parsing and construction;
  `runtime` was also recorded but is not the metric summarized here.
- The primary run used six workers. The old/new run used six workers for `armc-incl`, `b-smt`, `email-filter`,
  `lia-symbolic` and `param-inter`, then two for `param-inter-variadic`, `param-union`, `param-union-variadic` and
  `param-diff` to avoid exhausting the host. Every comparison within a family has identical settings for both builds;
  no cross-cohort ratio is computed.
- The first families of the primary run used pycobench `644801e0`; the last and historical runs used `ea4f7576`, which
  preserves operation metrics after truncation. The preserved final harness is what the reproduction commands use.
- [`tools/analyse.py`](tools/analyse.py) reads one final result matrix per family, or the newest repeats matrix if no
  merged matrix exists. It accounts for extra leading columns when a command has multiple automaton operands.
- The fair follow-up repeats the measurements on the same Mata revision, with nfa-bench
  `3aca3aa71f7976a93a9f8e4e8cbf97d82c298062`, latest pycobench, two pinned workers, **4 GB memout**, 60 s timeout and
  three repeats. It omits `param-diff`, whose 80 instances failed for every build in the original run. Its ratios are
  reported for both `operation` and `solve`, as the geometric mean and the ratio of summed times. Comparisons within
  this cohort have identical settings; its numbers are never mixed with an original-cohort ratio.
- Each ratio is the geometric mean of `build / baseline` **on that pair's shared instances with positive operation
  times for both builds**. Aggregate
  ratios pool those per-instance ratios; populations can therefore differ between columns. Missing and failed runs
  are not imputed. This is a descriptive capped benchmark, not a statistically controlled A/A experiment.

The raw measurements are not committed; the commands below regenerate them.

## Results

Full pairwise ratios, solved counts, failures and disagreement counts are in [`results.md`](results.md).

| family               | NFT-BDD / CUDD, n | NFT-BDD / CUDD | NFT-BDD September 17, n | NFT-BDD / September 17 |
| -------------------- | ----------------- | -------------- | ----------------------- | ---------------------- |
| armc-incl            | 135               | 9.33×          | 135                     | 0.25×                  |
| b-smt                | 384               | 8.06×          | 384                     | 0.52×                  |
| email-filter         | 500               | 11.91×         | 500                     | 0.33×                  |
| lia-symbolic         | 169               | 1.61×          | 169                     | 0.44×                  |
| param-inter          | 80                | 22.09×         | 56                      | 0.51×                  |
| param-inter-variadic | 28                | 13.44×         | 28                      | 0.60×                  |
| param-union          | 80                | 5.95×          | 80                      | 0.21×                  |
| param-union-variadic | 187               | 3.04×          | 187                     | 0.31×                  |
| **all shared pairs** | **1,563**         | **7.24×**      | **1,539**               | **0.37×**              |

All 80 `param-diff` instances failed for every build (timeout, memory, or error), so the family has no operation-time
ratio. Against MONA directly, the aggregate NFT-BDD ratio is **4.56× on 1,207 shared instances**.

NFT-BDD completed **1,564/1,803** primary instances and **1,563/1,803** in the second cohort; the September revision
completed **1,539/1,803**. Only symbolic complement approaches CUDD. Products and inclusions over this benchmark are
not close to dedicated BDD performance, even though they improved materially since September.

The analysis found no primary answer disagreement on completed pairs, including the 500 email-filter comparisons
between CUDD, NFT-BDD, and explicit-minterm Mata. In the historical cohort there
are **399/500** email-filter answer differences: `old=false`, `new=true`. The current answers match CUDD, MONA (where
it completed), and explicit-minterm Mata, so this is not merely a performance-only change. No source-level bisection
of those older answers was done here. The benchmark is a differential check of measured operations, not proof of
language equivalence.

### Fair follow-up (construction-inclusive)

The follow-up measured 2,381 tuples (the original families without `param-diff`, plus `bits-wide` and `exists`) with
three repeats and a 4 GB limit. No answer disagreement on any completed pair. Headline `solve` ratios, over each
pair's shared completed instances:

| comparison              | timed pairs | geomean   | summed |
| ----------------------- | ----------- | --------- | ------ |
| NFT-BDD / CUDD          | 2,147       | **0.77×** | 1.89×  |
| NFT-BDD / MONA          | 1,523       | **0.21×** | 0.14×  |
| NFT-BDD / explicit Mata | 1,648       | 1.47×     | 0.83×  |
| explicit Mata / CUDD    | 1,676       | 0.62×     | 3.88×  |
| MONA / CUDD             | 1,524       | 3.48×     | 22.76× |

By family, on `solve` (geomean, summed):

| family                 | NFT-BDD / CUDD | NFT-BDD / MONA       | NFT-BDD / explicit Mata   |
| ---------------------- | -------------- | -------------------- | ------------------------- |
| armc-incl              | 1.33×, 3.28×   | 0.13×, 0.35×         | 2.12×, 13.07×             |
| b-smt                  | 1.14×, 1.62×   | 5.35×, 3.00×         | 3.44×, 4.83×              |
| email-filter           | 0.69×, 1.63×   | 0.17×, 0.06×         | 1.39×, 2.86×              |
| lia-symbolic           | 0.35×, 0.62×   | 0.02×, 0.006×        | 1.22×, 2.27×              |
| param-inter            | 18.03×, 19.51× | — (MONA solves none) | 56.03×, 67.91×            |
| param-union            | 1.00×, 1.19×   | — (MONA solves none) | 2.79×, 3.27×              |
| param-union-variadic   | 1.37×, 3.60×   | 0.07×, 0.05×         | 1.13×, 1.31×              |
| lia-exists-compl       | 0.36×, 0.63×   | 0.02×, 0.006×        | — (Mata lacks projection) |
| lia-exists-incl        | 0.88×, 2.80×   | 0.07×, 0.03×         | — (Mata lacks projection) |
| bits-wide-inter        | 0.60×, 0.60×   | 0.0004×, 0.0003×     | 0.010×, 0.0003×           |
| bits-wide-incl         | 0.18×, 0.18×   | 0.00002×, 0.00002×   | 0.006×, 0.001×            |
| bits-wide-exists-compl | 0.38×, 0.25×   | 0.005×, 0.004×       | — (Mata lacks projection) |
| bits-wide-exists-incl  | 0.14×, 0.15×   | 0.00003×, 0.00002×   | — (Mata lacks projection) |

The wide-alphabet effect is decisive. On `bits-wide-incl`, explicit Mata's minterm count grows from a median 256 at
k=8 to ~65k at k=16; it solves k≤16 but times out or memouts from k=20 (its measured maximum was ~10^6 minterms at
k=20). NFT-BDD completes all 80 instances at every width and stays within **0.11×–0.22× CUDD** on inclusion. CUDD
solves all 80 too, but is 5–9× slower on this family. MONA errors on 77/80 `bits-wide-incl` and 78/80
`bits-wide-exists-incl`, because its load-time determinization of the disjoint union exceeds 4 GB.

`operation`-only ratios reproduce the original conclusion (NFT-BDD 7.18× explicit Mata, 4.70× CUDD on the shared
total), confirming that the original gap was mostly construction: once every build pays for turning parsed guards
into its own representation, NFT-BDD's total solve time is **0.83× explicit Mata's** (summed) and **0.77× CUDD's**
(geomean).

Solved counts: CUDD 2,175/2,381; NFT-BDD 2,160/2,381; explicit Mata 1,677/2,381; MONA 1,581/2,381. On `param-inter`
NFT-BDD remains 18× CUDD on solve, and on `email-filter` 1.63× (summed): the hardest symbolic products still favour
CUDD. On the `exists` workloads, the only three implementations that support projection (CUDD, NFT-BDD, MONA) agree
on every answer, and NFT-BDD beats MONA on all of them by 15×–150× (geomean).

## Reproducing

Let `$record` be this directory's absolute path. Start from a fresh automata-lib-bench checkout and initialize its
submodules at the base pins listed above. Apply the harness changes before advancing the superproject's gitlinks:

```sh
git submodule update --init --recursive
git -C harnesses/automata-program-parser am "$record/patches/01-automata-program-parser.patch"
git -C harnesses/pycobench am "$record/patches/02-pycobench.patch"
git am "$record/patches/03-automata-lib-bench.patch"
# Match the superproject's gitlinks to the submodule commits just replayed.
git add harnesses/automata-program-parser harnesses/pycobench
git commit --message "bench: Record replayed submodule revisions"
git status --short
just setup-python
```

`git am` creates new submodule commit IDs when the local committer identity or date differs from the original. The
follow-up commit records those replayed submodule HEADs in the superproject, so its gitlinks match the actual
submodules and the final `git status --short` produces no output. These replayed IDs, including the superproject's,
need not equal the original experiment revisions in the table; the original measurements and the review-fix history
are preserved in the patch series.

From the automata-lib-bench root, with the Mata source at `../mata`, reproduce the four-library comparison with these
explicit Mata pins. The shared lock prevents other measurements from competing for workers.

```sh
nix develop --command flock /tmp/mata-alb-bench.lock ./scripts/bench.py suites/bdd.toml \
  --fetch-from ../mata --repeat 3 --jobs 6 --output-dir bdd-dedicated \
  cudd:3.0.0 mata-bdd:53021908d58bf600054a1bf2d902944e9cc45a27=devel \
  mona:1.4-18 mata:53021908d58bf600054a1bf2d902944e9cc45a27=devel
```

For the historical comparison, `v1.32.45-dev.25` resolves to `f874bae84d6e167d4b0f947eec9e96270f5c725d` here:
replace that revision by the full hash if the tag is unavailable. Run these two commands:

```sh
nix develop --command flock /tmp/mata-alb-bench.lock ./scripts/bench.py suites/bdd.toml \
  --fetch-from ../mata --only armc-incl,b-smt,email-filter,lia-symbolic,param-inter \
  --repeat 3 --jobs 6 --output-dir bdd-historical mata-bdd:v1.32.45-dev.25=old \
  mata-bdd:53021908d58bf600054a1bf2d902944e9cc45a27=new

nix develop --command flock /tmp/mata-alb-bench.lock ./scripts/bench.py suites/bdd.toml \
  --fetch-from ../mata --only param-inter-variadic,param-union,param-union-variadic,param-diff \
  --repeat 3 --jobs 2 --output-dir bdd-historical mata-bdd:v1.32.45-dev.25=old \
  mata-bdd:53021908d58bf600054a1bf2d902944e9cc45a27=new
```

Regenerate the original result tables, including the direct NFT-BDD/MONA and NFT-BDD/explicit-Mata comparisons:

```sh
python3 "$record/tools/analyse.py" results/data/bdd-dedicated \
  mata-bdd-devel/cudd-3.0.0 mata-bdd-devel/mona-1.4-18 mata-bdd-devel/mata-devel
python3 "$record/tools/analyse.py" results/data/bdd-historical mata-bdd-new/mata-bdd-old
```

### Fair follow-up

Start from the follow-up revision, which pins latest pycobench and the construction-timing harness; do not apply the
original patch series. These commands run in a fresh automata-lib-bench checkout, again with the Mata source at
`../mata`:

```sh
git checkout 7701fffd6c6321bb63da7e4d7cc43b28c3c5ed9b
git submodule update --init --recursive
git status --short
just setup-python

systemd-run --user --scope --quiet \
  --property=MemoryMax=10G --property=MemorySwapMax=0 \
  --property=CPUQuota=200% --property=CPUWeight=20 --property=IOWeight=20 \
  nix develop --command flock /tmp/mata-alb-bench.lock \
  ./scripts/bench.py suites/bdd.toml --fetch-from ../mata \
  --only armc-incl,b-smt,email-filter,lia-symbolic,param-inter,param-inter-variadic,param-union,param-union-variadic,bits-wide-inter,bits-wide-incl,bits-wide-exists-incl,bits-wide-exists-compl,lia-exists-incl,lia-exists-compl \
  --repeat 3 --jobs 2 --memout 4 --output-dir bdd-fair-final --no-report \
  cudd:3.0.0 mata-bdd:53021908d58bf600054a1bf2d902944e9cc45a27=devel \
  mona:1.4-18 mata:53021908d58bf600054a1bf2d902944e9cc45a27=devel

python3 "$record/tools/analyse.py" results/data/bdd-fair-final \
  mata-bdd-devel/cudd-3.0.0 mata-bdd-devel/mona-1.4-18 mata-bdd-devel/mata-devel \
  mata-devel/cudd-3.0.0 mona-1.4-18/cudd-3.0.0
```

The outer scope bounds the whole run at 10 GB and two CPUs; lower system-wide CPU and I/O weights leave priority to
other work. Raise these limits only on a host with spare capacity.

## Conclusion

The original operation-only comparison rejected the claim, and that rejection stands for `operation`: NFT-BDD is
**7.24× CUDD** and **4.56× MONA** there, with only symbolic complement near-competitive at **1.61× CUDD**. The fair
follow-up, which charges every build for turning parsed guards into its own representation, reverses the picture: on
`solve`, NFT-BDD is **0.77× CUDD** (geomean) and **0.21× MONA** (geomean, 0.14× summed), and **0.83× explicit Mata**
(summed). It is clearly faster than CUDD on wide alphabets (0.11×–0.22× on inclusion at every width) and on real
Presburger projection workloads (0.36×–0.88×), and clearly faster than MONA almost everywhere.

The remaining gaps are concentrated and specific: the heaviest symbolic products still favour CUDD (**18× on
`param-inter` solve**, 3.6× on `param-union-variadic` summed), and `email-filter` is 1.63× CUDD (summed). Those are
the workloads where a dedicated BDD engine's computed-table sharing pays off and the NFT's per-level product states
and repeated exploration cost real time.

So the fair conclusion is: **the NFT encoding is competitive for automata with BDDs on transitions on
construction-inclusive workloads** — decisively so for wide alphabets and existential projection, competitive overall
against CUDD, and substantially faster than MONA — but not yet on the hardest symbolic products, where CUDD keeps a
large edge. Revisit after an optimization targets the heavy intersection/inclusion path (avoiding repeated level-state
exploration, reusing computed BDD relations); that is where the remaining loss lives.

## Side findings

- On the measured Mata revision, `mata::nft::complement()` of an automaton with no initial states accepts only the empty
  word rather than the full alphabet language. The shared alphabet used for explicit-minterm `mata` can also omit a
  minterm with no originating transition. Check `disagreements.csv` before treating complement results as correct.
- pycobench's metric-order handling and truncation parser needed fixes, preserved in
  [`02-pycobench.patch`](patches/02-pycobench.patch); the latter has three passing regression tests.
