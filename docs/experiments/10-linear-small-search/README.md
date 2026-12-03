---
id: EXP-10
title: Search small sorted vectors linearly instead of by binary search
status: rejected
date: 2026-12-03
base: 093463b8 (devel)
related: ["#321", "EXP-1"]
tags: [containers, performance, search]
---

# EXP-10: Linear search below a size threshold in `OrdVector`, `SmallOrdVector` and posts

## Question

Mata finds keys in sorted vectors by binary search (`std::lower_bound`): symbols in a state's post
(`Post::find()`, used by `Delta` and the NFT relations), states in an `OrdVector` (`StateSet`), and targets in a
`SmallOrdVector` (`SymbolPost::targets`). Most of these vectors are short. Would a linear scan below some size `X`
make Mata faster, and for which of these vectors and which `X`?

## What was tried

Every search of the three containers goes through one helper, `utils::search_lower_bound<Site>()`, with a
threshold per container ([`patches/`](patches/), each patch a base commit plus one variant against `093463b8`):

| site      | searches                                                                                       |
| --------- | ---------------------------------------------------------------------------------------------- |
| `set_*`   | `OrdVector<number>::find()` and `insert()`: `StateSet`, `OrdVector<Symbol>`                    |
| `post_*`  | `Post::find()` and `OrdVector<entry>::insert()`: the posts of `Delta` and of the NFT relations |
| `small_*` | `SmallOrdVector::find()`, `insert()` and the search step of its `insert(span)` merge           |

| variant   | change                                                                                    |
| --------- | ----------------------------------------------------------------------------------------- |
| `exit16`  | linear scan with an early exit for ranges of at most 16 elements, at every site           |
| `exit32`  | the same up to 32 elements                                                                |
| `count32` | up to 32 elements, a branch-free scan counting the elements below the key (no early exit) |
| `post16`  | `exit16` in the posts only (`post_*`): the delta-only version of the idea                 |
| `post8`   | the same up to 8 entries                                                                  |
| `post4`   | the same up to 4 entries                                                                  |
| `stats`   | no change in behaviour: counts the searched range sizes and found positions per site      |

The other binary searches in Mata (`lower_bound_from` in determinization, the symbol index of `operations.cc`,
`delta-keys.tpp`, `binary_search` over simulators) run over specialised arrays and were not changed: the profiles
below estimate their sampled search cost.

## Method

- **Where searches happen:** the `stats` build over a seeded sample of up to 40 instances per experiment
  ([`tools/sample.py`](tools/sample.py) for the TACAS'24 programs, drawn as EXP-1's profile drew them;
  [`tools/nft_sample.py`](tools/nft_sample.py) for the NFT suite's programs with z3-noodler's arguments), summarised
  by [`tools/stats_report.py`](tools/stats_report.py). The build turns `SIGTERM` into normal termination at the next
  search, so instances stopped by `timeout` still write their counts.
- **What searches cost:** `perf record --freq 2000` of a `RelWithDebInfo` build of `devel` over the same samples,
  samples attributed to the source line of the innermost inlined frame. Every `std::lower_bound` instantiation
  inlines to `std::__lower_bound` in libstdc++'s `stl_algobase.h` (lines 1502–1525 in GCC 16.2), so its share
  estimates the sampled search cost. It excludes samples on other lines, such as inlined comparator code and caller
  code, that a change can also affect ([`tools/lb_share.sh`](tools/lb_share.sh)).
- **Microbenchmark:** [`tools/micro.cc`](tools/micro.cc), `std::lower_bound` vs the two linear scans on
  `uint32_t` keys and on real `SymbolPost` entries, `n` = 1–128, 65,536 elements in total split into sets of `n`,
  a random set per query. Keys either uniform (100/50/0% hits, pooled) or at the end (the last key or one above all,
  half and half: the pattern the `stats` build found on the NFT programs). `tput` = independent queries, `lat` =
  each query depends on the previous result. `g++ 16.2 -O3 -DNDEBUG`, pinned to one core, minimum of 7 repeats per
  run. The implementations rotate through every execution position; the output records the order and timing of every
  repetition. [`tools/micro_summary.py`](tools/micro_summary.py) gives the median and range over 3 runs. The archived
  tables predate this counterbalancing and were not rerun.
- **End to end:** every build on every instance in shuffled order, 3 times, pinned to one core, the minimum counts;
  a byte copy of the `devel` binaries (`devel-aa`) is the A/A control. Timeout 30 s.
  - TACAS'24 Mata experiments through the automata-lib-bench `mata` interpreter builds, with EXP-1's
    [`run.py`](../1-ordvector-flat-set/tools/run.py) unchanged (memory limit 7 GB heavy / 3 GB light). Metric:
    `overall - mataparsing - mataminterm`, over instances where `devel` takes at least 1 ms.
  - The NFT suite's `nft-compose`, `nft-apply` and `nft-project` cc-programs with z3-noodler's arguments, up to 400
    inputs per experiment drawn with a seed ([`tools/nft_run.py`](tools/nft_run.py), memory limit 3 GB), twice:
    seed 2 with `exit16`, `exit32`, `count32`, `post16`; seed 3 with `exit16`, `post4`, `post8`, `post16`. Metric:
    the sum of the program's `operation` lines, over instances where `devel` takes at least 1 µs (`measure_auto`
    times an operation shorter than 10 ms as the median of 5 batches of at least 10 ms each).
  - Analysis by [`tools/analyse.py`](tools/analyse.py): EXP-1's script with the time threshold as an option. It also
    compares every printed `result` of every repeat against `devel`.
- **Correctness:** `exit32` and `count32` (which run every scan the other variants run) passed the C++ unit tests
  in Release (`just tests-cpp wip <dir> release`: 667 test cases, 665 passed, 2 skipped). No `result` differed
  from `devel` in any end-to-end run.
- The raw measurements were not kept; [Reproducing](#reproducing) regenerates them.

## Results

Full tables in [`results.md`](results.md).

- **The TACAS'24 programs hardly search.** Automata are built by appending sorted transitions and the algorithms walk
  posts in step, so 6 of the 12 sampled experiments made no search at all in the three containers. The others made
  at most 299,309 searches over 40 instances, nearly all `StateSet` lookups. `std::lower_bound` shows up in 3 of the
  12 profiles, with at most 4 samples (0.32% of `lia-explicit`).
- **The NFT programs search posts often, mostly at their end.** `Post::find()` ran 318 million times over the NFT
  sample (batch repetitions included), in `nft-apply-language(-backward)` on posts with a median of 24–28 entries.
  The searched key lies mostly at or behind the last entry: its mean position is 0.87–0.99 of the post there, and
  0.69–0.99 in the other experiments except `nft-project` (0.54, 1,108 searches). Still, `std::lower_bound` takes
  only 0.3–2.3% of the samples.
- **Microbenchmark.** With keys spread over the range, the early-exit scan is 0.76–0.91× of `std::lower_bound` at
  8–32 elements. The branch-free count on `uint32_t` is 0.33–0.43× on independent queries, 0.79–0.87× on dependent
  ones. With keys at the end, as the NFT programs search, binary search does not grow with the size (8.6–15.3 ns on
  `uint32_t`, 11.1–25.9 ns on `SymbolPost`, from 1 to 128 elements), as predictable branches would. Then the
  early-exit scan costs 1.09–2.19× at 8–32 elements, about the same at 4, and wins only at 1–2 elements on
  independent queries (0.88–0.94×).
- **End to end, `exit32`, `post16`, and `count32` in NFT seed 2 move farther from 1 than the A/A control.**
  Geometric means of the operation time against `devel`:

  | run                           | instances | devel-aa | exit16 | exit32 | count32 | post16 | post8 | post4 |
  | ----------------------------- | --------: | -------: | -----: | -----: | ------: | -----: | ----: | ----: |
  | TACAS'24 (`devel` >= 1 ms)    |      2206 |    0.997 |  1.000 |  0.999 |   1.005 |  0.998 |       |       |
  | NFT, seed 2 (`devel` >= 1 µs) |      2168 |    1.001 |  0.999 |  1.004 |   1.014 |  0.998 |       |       |
  | NFT, seed 3 (`devel` >= 1 µs) |      2168 |    1.000 |  0.999 |        |         |  0.999 | 0.997 | 0.998 |

  Two NFT experiments moved in both runs, in opposite directions, against an A/A control at 0.999–1.001. Every
  early-exit variant made `nft-apply-literal` 1.6–3.0% faster (geometric mean; its 400 instances take 0.01 s in
  total), and every variant made `nft-apply-language-backward` 2.0–3.1% slower. `post4` matches `post16` in both,
  although it scans only posts of at most 4 entries, so the effect does not follow the length of the scan. A likely
  cause, not verified, is how the changed `find()` compiles into its callers.

- **Correctness:** no test failure and no differing `result` (see Method).

## Reproducing

All commands below name this record's directory as `$record`: the absolute path of
`docs/experiments/10-linear-small-search` in a mata checkout that contains it. The scripts run from there, nothing
is copied.

Everything else runs from a checkout of [automata-lib-bench](https://github.com/VeriFIT/automata-lib-bench) at
`4187e194` with its submodules at the pinned commits (`benchmarks/nfa-bench` at `3aca3aa7`,
`harnesses/automata-program-parser` at `74c87958`), inside its `nix develop` shell. The scripts resolve `./bin`,
`./inputs`, `./emp-programs`, `./benchmarks` and `./build/versions` from the working directory.

1. In `subjects/mata`, one branch per variant: `git switch --create exp/<variant> 093463b8` and
   `git am "$record/patches/<variant>.patch"` for `stats`, `exit16`, `exit32`, `count32`, `post16`, `post8`,
   `post4`, `back16`, `back32`, `postback32` and `product-fwd-eps`; each patch holds the shared base commit and the
   variant.
2. Build the interpreters and the NFT programs of the baseline and every variant (slug = variant name), the
   `RelWithDebInfo` baseline for the profiles, and the A/A copies:

   ```sh
   for spec in 093463b8=devel exp/stats=stats exp/exit16=exit16 exp/exit32=exit32 exp/count32=count32 \
       exp/post16=post16 exp/post8=post8 exp/post4=post4 exp/back16=back16 exp/back32=back32 \
       exp/postback32=postback32 exp/product-fwd-eps=product-fwd-eps; do
       ./scripts/build_version.sh mata "${spec%%=*}" "${spec#*=}"
       for p in nft-compose nft-apply nft-project; do
           ./scripts/build_version.sh --program "cc-programs/$p.cc" mata "${spec%%=*}" "${spec#*=}"
       done
   done
   ./scripts/build_version.sh --build-mode RelWithDebInfo mata 093463b8 devel-rwdi
   for p in nft-compose nft-apply nft-project; do
       ./scripts/build_version.sh --build-mode RelWithDebInfo --program "cc-programs/$p.cc" mata 093463b8 devel-rwdi
   done
   cp bin/mata-devel bin/mata-devel-aa
   mkdir --parents build/versions/mata/devel-aa/mata
   cp --recursive build/versions/mata/devel/mata/programs build/versions/mata/devel-aa/mata/
   ```

3. Searched range sizes and profiles (`PERF` selects the `perf` binary):

   ```sh
   python3 "$record/tools/sample.py" stats "$PWD/bin/mata-stats" stats
   python3 "$record/tools/nft_sample.py" stats build/versions/mata/stats/mata/programs nft-stats
   python3 "$record/tools/stats_report.py" stats/*.txt
   python3 "$record/tools/stats_report.py" nft-stats/*.txt
   python3 "$record/tools/sample.py" perf "$PWD/bin/mata-devel-rwdi" profile
   python3 "$record/tools/nft_sample.py" perf build/versions/mata/devel-rwdi/mata/programs nft-profile
   "$record/tools/lb_share.sh" profile/*.data nft-profile/*.data
   ```

4. End to end, inside the memory cap the runs used (the core numbers assume 16 cores; about 75 minutes for the
   TACAS'24 run and 40 minutes per NFT run):

   ```sh
   builds="devel devel-aa exit16 exit32 count32 post16"
   run=$record/../1-ordvector-flat-set/tools/run.py
   systemd-run --user --scope --quiet --property=MemoryMax=24G --property=MemorySwapMax=0 --collect sh -c '
       python3 "$1/tools/nft_run.py" nft.jsonl $3 &&
       python3 "$1/tools/nft_run.py" --seed 3 nft-seed3.jsonl devel devel-aa exit16 post4 post8 post16 &&
       python3 "$2" heavy heavy.jsonl $3 && python3 "$2" light light.jsonl $3' sh "$record" "$run" "$builds"
   python3 "$record/tools/analyse.py" devel heavy.jsonl light.jsonl
   python3 "$record/tools/analyse.py" --min-time 1e-6 devel nft.jsonl
   python3 "$record/tools/analyse.py" --min-time 1e-6 devel nft-seed3.jsonl
   ```

5. Follow-up end to end, with the same memory cap:

   ```sh
   systemd-run --user --scope --quiet --property=MemoryMax=24G --property=MemorySwapMax=0 --collect sh -c '
       python3 "$1/tools/nft_run.py" nft-back.jsonl devel devel-aa back16 back32 postback32 &&
       python3 "$2" heavy heavy-back.jsonl devel devel-aa back16 back32 postback32 product-fwd-eps &&
       python3 "$2" light light-back.jsonl devel devel-aa back16 back32 postback32 product-fwd-eps' sh "$record" "$run"
   python3 "$record/tools/analyse.py" --min-time 1e-6 devel nft-back.jsonl
   python3 "$record/tools/analyse.py" devel heavy-back.jsonl light-back.jsonl
   ```

6. Microbenchmarks, against the installed headers and library of the `devel` build. The second build uses the
   archived backward scan in place of the count scan:

   ```sh
   prefix=build/versions/mata/devel/mata/prefix
   g++ -std=gnu++23 -O3 -DNDEBUG -I "$prefix/include" "$record/tools/micro.cc" "$prefix/lib64/libmata.a" -o micro-forward
   for i in 1 2 3; do taskset --cpu-list 3 ./micro-forward > "micro-forward-$i.txt"; done
   python3 "$record/tools/micro_summary.py" micro-forward-*.txt
   g++ -std=gnu++23 -O3 -DNDEBUG -DMATA_LINEAR_BACK -I "$prefix/include" "$record/tools/micro.cc" \
       "$prefix/lib64/libmata.a" -o micro-back
   for i in 1 2 3; do taskset --cpu-list 3 ./micro-back > "micro-back-$i.txt"; done
   python3 "$record/tools/micro_summary.py" micro-back-*.txt
   ```

## Conclusion

Rejected, for all three containers and every threshold tried. The idea holds in isolation, where a key is equally
likely anywhere in a short range. Mata's real searches do not look like that. The TACAS'24 programs barely search at
all, and the NFT programs search mostly for keys at or behind the end of a post, where binary search is cheap and a
forward scan does the most work. Even there, `std::__lower_bound` accounts for at most 2.3% of the sampled profile;
that share excludes other lines a change can affect. In NFT seed 2, `exit32`, `post16`, and `count32` move farther
from 1 than the A/A control, and no variant improves consistently. The two experiments that do move, move in opposite
directions regardless of the threshold.

Worth revisiting only if a profile shows `std::__lower_bound` (or `Post::find()`) taking a real share of time,
say 5% or more, on keys spread over posts of up to about 32 entries; [`tools/sample.py`](tools/sample.py) or
[`tools/nft_sample.py`](tools/nft_sample.py) with the `stats` patch shows both. A program that adds transitions out
of order or looks up `post(state, symbol)` in a loop could produce such searches. The scan from the back, the one
variant that suits the searches at the end of a post, was tried in a follow-up and does not help either.

## Side findings

- Which `Post::find()` calls of the NFT operations search at the end of the post was not traced. Lookups of
  `EPSILON` or `DONT_CARE` (`EPSILON - 1`), which sort after every ordinary symbol, would produce that pattern; this
  is an inference, not verified.
- `Post::first_epsilon_it()`, a linear scan from the back of a post, took 3.1% of the `param-inter` profile. The
  product in `src/nfa/product.cc` calls it twice for every product state it takes off the worklist. The annotated
  samples sit on the first load of the post (its end pointer and last entry), so they are most likely the cache miss
  of reaching the post, not the scan (inferred from the annotation, not measured with cache counters).
- The `devel` index of this directory had the EXP-9 row split off the table by a blank line and a doubled pipe; fixed
  in the commit before this record.

## Follow-up: scanning from the back, and the product's epsilon bound

Base `093463b8`, the same machine and runners as above. Patches in [`patches/`](patches/):

| variant           | change                                                                                        |
| ----------------- | --------------------------------------------------------------------------------------------- |
| `back16`          | the early-exit scan runs from the back (`MATA_LINEAR_BACK`), up to 16 elements at every site  |
| `back32`          | the same up to 32 elements                                                                    |
| `postback32`      | the same in the posts of delta only                                                           |
| `product-fwd-eps` | the product's merge stops at the first epsilon itself; no `first_epsilon_it()` scan before it |

- **Microbenchmark** (`micro.cc` built with `MATA_LINEAR_BACK`, 3 runs, median; the `count` columns then report the
  backward scan): keys at the end of the range (the NFT pattern) take 0.59-0.98× of `std::lower_bound` from 2 to 64
  elements; uniformly spread keys 0.80-1.06×. In isolation it beats both binary search and the forward scan wherever
  the NFT programs search.
- **End to end, NFT** (seed 2, geometric mean vs `devel`, A/A at 0.997-1.002): `back16` 1.001, `back32` 0.999,
  `postback32` 0.996 overall. `nft-apply-language` 0.989-0.990, `nft-apply-literal` 0.976-0.992 (0.01 s in total),
  and `nft-apply-language-backward` again 1.013-1.020 slower, the same split as the forward scans.
- **End to end, TACAS'24** (2208 instances): `back16` 1.001, `back32` 1.003, `postback32` 1.002 against A/A 0.998.
  `product-fwd-eps` 1.007 overall, and slower where the product runs: `param-inter` 1.052 and
  `param-inter-variadic` 1.038 (totals 1.055, 1.023). Likely, not verified: the miss of reaching the post only moves
  to the merge, which then also tests every symbol against the epsilon bound.
- **Correctness:** `back32` and `product-fwd-eps` pass the C++ unit tests in Release (667 test cases, 665 passed, 2
  skipped); no `result` differed from `devel`.

Both rejected: the backward scan wins the microbenchmark but the searches are too small a share of the time to
show end to end, and `first_epsilon_it()` costs the first touch of the post, which any order of reading pays.
