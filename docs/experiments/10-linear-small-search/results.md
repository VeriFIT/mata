# EXP-10 results

Summary tables of the measurements, produced by the scripts in [`tools/`](tools/); see the [record](README.md) for
the setup and how to reproduce them.

## Searched range sizes

The `stats` build over the seeded samples ([`tools/stats_report.py`](tools/stats_report.py)): calls per site, the
share of calls on ranges of at most `n` elements, the median size (`<=128`: the bucket (64, 128], `>1048576`: the
open-ended last bucket), and the mean position of the result relative to the range on ranges of 2 to 64 elements
(0: the first element, 1: past the last).

### TACAS'24 programs, up to 40 instances per experiment

Experiments without a row (`armc-incl`, `email-filter`, `regexps-det-min`, `noodler-inter`, `param-inter`,
`param-union`) made no search in any of the three containers.

| experiment     | site      |   calls |   <= 4 |   <= 8 |  <= 16 |  <= 32 | median n | position |
| -------------- | --------- | ------: | -----: | -----: | -----: | -----: | -------: | -------: |
| b-smt          | set_find  |  22,418 |  99.8% | 100.0% | 100.0% | 100.0% |        4 |     0.35 |
| lia-explicit   | set_find  | 299,309 |   0.0% |   0.0% |   1.0% |  48.0% |    <=128 |     0.48 |
| lia-symbolic   | set_find  |  35,571 |   2.2% |  91.1% | 100.0% | 100.0% |        8 |     0.44 |
| noodler-compl  | set_find  |   6,186 |   0.2% |   0.6% |   3.4% |  78.1% |       18 |     0.49 |
| noodler-concat | post_find |      40 |   0.0% |   0.0% |   0.0% |   0.0% |       52 |     0.00 |
| param-diff     | set_find  |  83,830 | 100.0% | 100.0% | 100.0% | 100.0% |        4 |     0.13 |

### NFT programs, up to 40 inputs per experiment

The cc-programs repeat an operation shorter than 10 ms in batches (`measure_auto`), so the counts and distributions
are repetition-weighted: operations with more repetitions contribute more calls.

| experiment                  | site         |       calls |   <= 4 |   <= 8 |  <= 16 |  <= 32 | median n | position |
| --------------------------- | ------------ | ----------: | -----: | -----: | -----: | -----: | -------: | -------: |
| nft-apply-language-backward | set_find     |      61,488 | 100.0% | 100.0% | 100.0% | 100.0% |        1 |        – |
| nft-apply-language-backward | post_find    |  75,942,695 |  37.5% |  40.1% |  42.9% |  50.9% |       28 |     0.99 |
| nft-apply-language-backward | post_insert  |     779,100 |  15.3% |  29.9% |  53.0% |  74.9% |       15 |     0.85 |
| nft-apply-language-backward | small_insert |       7,806 | 100.0% | 100.0% | 100.0% | 100.0% |        2 |     0.49 |
| nft-apply-language          | set_find     |      32,984 | 100.0% | 100.0% | 100.0% | 100.0% |        1 |        – |
| nft-apply-language          | post_find    |  55,402,374 |  27.7% |  31.3% |  39.1% |  61.4% |       24 |     0.87 |
| nft-apply-language          | post_insert  |   5,143,584 |  14.7% |  30.4% |  59.2% |  83.3% |       14 |     0.86 |
| nft-apply-language          | small_insert |         970 | 100.0% | 100.0% | 100.0% | 100.0% |        2 |     0.50 |
| nft-apply-language          | small_merge  |      61,971 |  44.5% |  51.4% |  68.1% |  87.9% |        8 |     0.69 |
| nft-apply-literal           | set_find     |   2,121,728 | 100.0% | 100.0% | 100.0% | 100.0% |        1 |        – |
| nft-apply-literal           | post_find    | 101,570,912 |  90.9% |  90.9% |  91.3% |  92.2% |        1 |     0.75 |
| nft-apply-literal           | post_insert  |      82,432 | 100.0% | 100.0% | 100.0% | 100.0% |        1 |        – |
| nft-apply-literal           | small_insert |          80 | 100.0% | 100.0% | 100.0% | 100.0% |        2 |     0.00 |
| nft-apply-literal           | small_merge  |       5,376 | 100.0% | 100.0% | 100.0% | 100.0% |        2 |     0.00 |
| nft-compose-pair            | post_find    |  53,501,288 |  65.5% |  66.0% |  67.5% |  69.4% |        1 |     0.99 |
| nft-compose-pair            | post_insert  |     260,644 |  65.4% |  75.2% |  90.7% |  94.9% |        1 |     0.82 |
| nft-length-formula-1-0      | post_find    |  31,849,078 |  97.5% |  97.9% |  98.1% |  98.5% |        1 |     0.69 |
| nft-length-formula-1-0      | post_insert  |     459,896 |  99.6% |  99.7% |  99.9% |  99.9% |        1 |     0.56 |
| nft-length-formula-1-0      | small_insert |       1,938 |  43.7% |  51.9% |  64.3% |  85.9% |        7 |     0.60 |
| nft-project                 | set_find     |     580,608 | 100.0% | 100.0% | 100.0% | 100.0% |        1 |        – |
| nft-project                 | post_find    |       1,108 |  98.9% |  98.9% |  98.9% | 100.0% |        1 |     0.54 |
| nft-project                 | small_insert |         136 | 100.0% | 100.0% | 100.0% | 100.0% |        2 |     0.00 |

## Profile of `devel`

Share of `perf` samples whose innermost inlined frame is in libstdc++'s binary searches
([`tools/lb_share.sh`](tools/lb_share.sh)): `std::__lower_bound`, to which every `std::lower_bound` call of Mata
inlines, and the `std::ranges` binary searches. Whole processes, parsing included. The non-zero TACAS'24 shares are
one sample each for `b-smt` and `noodler-compl`, and 4 of 1,233 samples for `lia-explicit`.

| experiment                  | samples | std::lower_bound % | ranges binary searches % |
| --------------------------- | ------: | -----------------: | -----------------------: |
| armc-incl                   |      4K |               0.00 |                     0.16 |
| b-smt                       |     121 |               0.83 |                     0.00 |
| email-filter                |     471 |               0.00 |                     0.00 |
| lia-explicit                |      1K |               0.32 |                     0.00 |
| lia-symbolic                |      3K |               0.00 |                     0.00 |
| noodler-compl               |      85 |               1.18 |                     0.00 |
| noodler-concat              |     936 |               0.00 |                     0.00 |
| noodler-inter               |     205 |               0.00 |                     0.00 |
| param-diff                  |    923K |               0.00 |                     0.00 |
| param-inter                 |     14K |               0.00 |                     0.00 |
| param-union                 |      1K |               0.00 |                     0.00 |
| regexps-det-min             |    616K |               0.00 |                     0.00 |
| nft-apply-language-backward |     23K |               2.28 |                     0.00 |
| nft-apply-language          |     24K |               1.68 |                     0.00 |
| nft-apply-literal           |     25K |               1.80 |                     0.00 |
| nft-compose-pair            |     17K |               1.43 |                     0.00 |
| nft-length-formula-1-0      |     13K |               0.70 |                     0.00 |
| nft-project                 |     25K |               0.32 |                     0.22 |

## Microbenchmark

[`tools/micro.cc`](tools/micro.cc) against the headers of `093463b8`, 3 runs summarised by
[`tools/micro_summary.py`](tools/micro_summary.py). `std ns` is the time of `std::lower_bound` per query; `exit`
(early-exit scan) and `count` (branch-free scan) are relative to it, the median over the runs with the range in
parentheses. `uniform` pools the 100/50/0% hit rates; `end` asks for the last key or one above all of them.

| element    | mode | keys    |   n | std ns |             exit |            count |
| ---------- | ---- | ------- | --: | -----: | ---------------: | ---------------: |
| SymbolPost | lat  | end     |   1 |   17.6 | 1.01 (0.87–1.01) | 1.26 (1.17–1.26) |
| SymbolPost | lat  | end     |   2 |   25.9 | 0.99 (0.98–0.99) | 1.28 (1.27–1.30) |
| SymbolPost | lat  | end     |   3 |   16.3 | 1.00 (0.99–1.00) | 1.28 (1.27–1.28) |
| SymbolPost | lat  | end     |   4 |   22.3 | 1.02 (1.01–1.02) | 1.37 (1.36–1.37) |
| SymbolPost | lat  | end     |   6 |   21.8 | 1.14 (1.11–1.14) | 1.40 (1.38–1.41) |
| SymbolPost | lat  | end     |   8 |   19.8 | 1.12 (1.10–1.13) | 1.45 (1.44–1.48) |
| SymbolPost | lat  | end     |  12 |   19.7 | 1.25 (1.24–1.33) | 1.78 (1.74–1.87) |
| SymbolPost | lat  | end     |  16 |   19.5 | 1.23 (1.22–1.33) | 1.69 (1.62–1.71) |
| SymbolPost | lat  | end     |  24 |   18.0 | 1.60 (1.57–1.62) | 2.05 (2.02–2.07) |
| SymbolPost | lat  | end     |  32 |   16.4 | 1.80 (1.77–1.83) | 2.15 (2.13–2.18) |
| SymbolPost | lat  | end     |  48 |   16.8 | 2.42 (2.33–2.77) | 2.43 (2.39–2.47) |
| SymbolPost | lat  | end     |  64 |   16.6 | 2.71 (2.71–2.74) | 2.60 (2.59–2.92) |
| SymbolPost | lat  | end     | 128 |   17.7 | 4.76 (4.48–4.79) | 3.77 (3.57–3.83) |
| SymbolPost | lat  | uniform |   1 |   28.6 | 0.91 (0.90–1.01) | 1.16 (1.14–1.25) |
| SymbolPost | lat  | uniform |   2 |   25.2 | 1.02 (1.00–1.02) | 1.02 (1.01–1.03) |
| SymbolPost | lat  | uniform |   3 |   24.2 | 0.98 (0.98–0.99) | 0.99 (0.98–1.00) |
| SymbolPost | lat  | uniform |   4 |   24.6 | 0.98 (0.98–0.99) | 0.96 (0.96–0.96) |
| SymbolPost | lat  | uniform |   6 |   26.1 | 0.95 (0.93–0.96) | 0.89 (0.88–0.89) |
| SymbolPost | lat  | uniform |   8 |   25.2 | 0.91 (0.90–0.92) | 0.88 (0.86–0.94) |
| SymbolPost | lat  | uniform |  12 |   26.8 | 0.90 (0.89–0.92) | 1.03 (1.02–1.07) |
| SymbolPost | lat  | uniform |  16 |   26.6 | 0.83 (0.82–0.85) | 1.00 (0.99–1.00) |
| SymbolPost | lat  | uniform |  24 |   29.4 | 0.83 (0.80–0.84) | 1.01 (1.01–1.02) |
| SymbolPost | lat  | uniform |  32 |   29.8 | 0.86 (0.85–0.87) | 0.99 (0.98–1.00) |
| SymbolPost | lat  | uniform |  48 |   33.5 | 0.90 (0.87–0.94) | 1.02 (1.01–1.13) |
| SymbolPost | lat  | uniform |  64 |   34.6 | 0.96 (0.94–1.02) | 1.08 (1.07–1.24) |
| SymbolPost | lat  | uniform | 128 |   39.9 | 1.26 (1.21–1.29) | 1.34 (1.34–1.57) |
| SymbolPost | tput | end     |   1 |   11.1 | 0.89 (0.89–0.92) | 1.00 (1.00–1.04) |
| SymbolPost | tput | end     |   2 |   12.1 | 0.88 (0.87–0.88) | 0.95 (0.94–0.95) |
| SymbolPost | tput | end     |   3 |   12.3 | 0.93 (0.92–0.93) | 0.99 (0.99–0.99) |
| SymbolPost | tput | end     |   4 |   11.8 | 1.00 (0.99–1.00) | 1.04 (1.03–1.04) |
| SymbolPost | tput | end     |   6 |   12.6 | 1.08 (1.08–1.09) | 1.10 (1.09–1.10) |
| SymbolPost | tput | end     |   8 |   12.4 | 1.16 (1.16–1.32) | 1.18 (1.18–1.33) |
| SymbolPost | tput | end     |  12 |   13.2 | 1.33 (1.32–1.51) | 1.35 (1.35–1.38) |
| SymbolPost | tput | end     |  16 |   13.0 | 1.70 (1.43–1.82) | 1.53 (1.45–1.73) |
| SymbolPost | tput | end     |  24 |   13.6 | 1.80 (1.75–1.81) | 1.71 (1.69–1.72) |
| SymbolPost | tput | end     |  32 |   13.0 | 2.04 (2.02–2.06) | 1.92 (1.89–1.94) |
| SymbolPost | tput | end     |  48 |   13.8 | 2.68 (2.59–3.04) | 2.32 (2.30–2.44) |
| SymbolPost | tput | end     |  64 |   13.9 | 3.13 (3.09–3.19) | 2.61 (2.57–2.62) |
| SymbolPost | tput | end     | 128 |   14.8 | 5.16 (5.09–5.24) | 4.07 (3.81–4.31) |
| SymbolPost | tput | uniform |   1 |    8.7 | 0.89 (0.84–0.90) | 1.04 (0.99–1.06) |
| SymbolPost | tput | uniform |   2 |   13.4 | 0.88 (0.87–0.88) | 0.62 (0.61–0.64) |
| SymbolPost | tput | uniform |   3 |   16.0 | 0.86 (0.86–0.86) | 0.52 (0.51–0.52) |
| SymbolPost | tput | uniform |   4 |   17.2 | 0.86 (0.86–0.87) | 0.49 (0.49–0.49) |
| SymbolPost | tput | uniform |   6 |   20.5 | 0.83 (0.82–0.84) | 0.47 (0.46–0.48) |
| SymbolPost | tput | uniform |   8 |   22.0 | 0.82 (0.81–0.88) | 0.48 (0.47–0.65) |
| SymbolPost | tput | uniform |  12 |   25.2 | 0.82 (0.82–0.90) | 0.43 (0.42–0.65) |
| SymbolPost | tput | uniform |  16 |   27.3 | 0.80 (0.79–0.86) | 0.45 (0.44–0.65) |
| SymbolPost | tput | uniform |  24 |   30.9 | 0.82 (0.78–0.83) | 0.54 (0.52–0.55) |
| SymbolPost | tput | uniform |  32 |   33.3 | 0.84 (0.81–0.84) | 0.55 (0.54–0.55) |
| SymbolPost | tput | uniform |  48 |   37.9 | 0.87 (0.86–0.93) | 0.66 (0.66–0.84) |
| SymbolPost | tput | uniform |  64 |   40.4 | 0.92 (0.91–0.95) | 0.72 (0.72–0.86) |
| SymbolPost | tput | uniform | 128 |   47.3 | 1.29 (1.29–1.29) | 1.09 (1.04–1.15) |
| uint32     | lat  | end     |   1 |   11.0 | 1.02 (1.01–1.02) | 1.18 (1.17–1.18) |
| uint32     | lat  | end     |   2 |   14.4 | 0.99 (0.98–0.99) | 1.17 (1.16–1.17) |
| uint32     | lat  | end     |   3 |   10.4 | 1.01 (1.01–1.02) | 1.16 (1.16–1.17) |
| uint32     | lat  | end     |   4 |   13.5 | 1.03 (1.03–1.03) | 1.39 (1.38–1.39) |
| uint32     | lat  | end     |   6 |   13.7 | 1.04 (1.03–1.04) | 1.39 (1.39–1.40) |
| uint32     | lat  | end     |   8 |   13.1 | 1.09 (1.02–1.09) | 1.40 (1.40–1.41) |
| uint32     | lat  | end     |  12 |   13.6 | 1.17 (1.07–1.17) | 1.41 (1.31–1.41) |
| uint32     | lat  | end     |  16 |   12.9 | 1.35 (1.23–1.35) | 1.49 (1.39–1.49) |
| uint32     | lat  | end     |  24 |   13.2 | 1.52 (1.51–1.52) | 1.52 (1.51–1.52) |
| uint32     | lat  | end     |  32 |   13.2 | 1.79 (1.78–1.80) | 1.64 (1.64–1.64) |
| uint32     | lat  | end     |  48 |   13.5 | 2.37 (2.36–2.41) | 1.81 (1.80–1.82) |
| uint32     | lat  | end     |  64 |   13.8 | 2.96 (2.96–2.96) | 1.97 (1.94–1.98) |
| uint32     | lat  | end     | 128 |   15.3 | 5.06 (4.98–5.36) | 2.90 (2.73–3.09) |
| uint32     | lat  | uniform |   1 |   11.8 | 1.03 (1.03–1.04) | 1.16 (1.16–1.18) |
| uint32     | lat  | uniform |   2 |   14.3 | 1.02 (1.00–1.05) | 0.99 (0.99–0.99) |
| uint32     | lat  | uniform |   3 |   14.3 | 0.98 (0.98–0.98) | 0.88 (0.88–0.88) |
| uint32     | lat  | uniform |   4 |   15.4 | 0.98 (0.97–0.98) | 1.01 (1.01–1.01) |
| uint32     | lat  | uniform |   6 |   17.0 | 0.90 (0.90–0.90) | 0.93 (0.93–0.94) |
| uint32     | lat  | uniform |   8 |   17.7 | 0.84 (0.84–0.88) | 0.87 (0.86–0.90) |
| uint32     | lat  | uniform |  12 |   19.3 | 0.83 (0.81–0.83) | 0.83 (0.83–0.88) |
| uint32     | lat  | uniform |  16 |   20.5 | 0.81 (0.81–0.83) | 0.82 (0.80–0.86) |
| uint32     | lat  | uniform |  24 |   22.0 | 0.81 (0.80–0.81) | 0.79 (0.79–0.79) |
| uint32     | lat  | uniform |  32 |   23.4 | 0.86 (0.85–0.86) | 0.79 (0.79–0.79) |
| uint32     | lat  | uniform |  48 |   24.9 | 1.10 (1.08–1.11) | 0.83 (0.82–0.84) |
| uint32     | lat  | uniform |  64 |   28.3 | 1.18 (1.17–1.21) | 0.82 (0.82–0.85) |
| uint32     | lat  | uniform | 128 |   33.2 | 1.90 (1.89–1.90) | 1.20 (1.17–1.21) |
| uint32     | tput | end     |   1 |    8.6 | 0.94 (0.90–0.94) | 1.04 (0.99–1.04) |
| uint32     | tput | end     |   2 |    9.2 | 0.92 (0.91–0.92) | 0.96 (0.96–0.96) |
| uint32     | tput | end     |   3 |    8.9 | 1.00 (0.99–1.00) | 0.99 (0.99–0.99) |
| uint32     | tput | end     |   4 |    8.9 | 1.05 (1.05–1.05) | 1.16 (1.16–1.18) |
| uint32     | tput | end     |   6 |    9.7 | 1.05 (1.05–1.05) | 1.14 (1.14–1.14) |
| uint32     | tput | end     |   8 |    9.4 | 1.19 (1.18–1.21) | 1.18 (1.17–1.19) |
| uint32     | tput | end     |  12 |   10.3 | 1.27 (1.21–1.28) | 1.18 (1.12–1.18) |
| uint32     | tput | end     |  16 |    9.8 | 1.54 (1.53–1.54) | 1.33 (1.28–1.33) |
| uint32     | tput | end     |  24 |   10.6 | 1.76 (1.73–1.77) | 1.40 (1.38–1.41) |
| uint32     | tput | end     |  32 |   10.4 | 2.19 (2.17–2.21) | 1.64 (1.64–1.65) |
| uint32     | tput | end     |  48 |   11.2 | 2.80 (2.80–2.81) | 1.89 (1.85–1.90) |
| uint32     | tput | end     |  64 |   11.2 | 3.63 (3.46–3.63) | 2.27 (2.19–2.27) |
| uint32     | tput | end     | 128 |   12.0 | 6.43 (6.41–6.50) | 3.64 (3.62–3.76) |
| uint32     | tput | uniform |   1 |    6.0 | 0.95 (0.94–0.96) | 1.08 (1.07–1.09) |
| uint32     | tput | uniform |   2 |   10.1 | 0.93 (0.89–0.93) | 0.61 (0.55–0.67) |
| uint32     | tput | uniform |   3 |   12.4 | 0.88 (0.88–0.89) | 0.40 (0.40–0.40) |
| uint32     | tput | uniform |   4 |   13.3 | 0.90 (0.89–0.91) | 0.42 (0.41–0.43) |
| uint32     | tput | uniform |   6 |   16.2 | 0.81 (0.81–0.82) | 0.36 (0.36–0.36) |
| uint32     | tput | uniform |   8 |   17.6 | 0.81 (0.81–0.83) | 0.33 (0.33–0.40) |
| uint32     | tput | uniform |  12 |   20.6 | 0.76 (0.76–0.78) | 0.33 (0.33–0.35) |
| uint32     | tput | uniform |  16 |   22.3 | 0.76 (0.76–0.78) | 0.34 (0.34–0.38) |
| uint32     | tput | uniform |  24 |   24.7 | 0.78 (0.78–0.78) | 0.39 (0.39–0.41) |
| uint32     | tput | uniform |  32 |   27.3 | 0.81 (0.80–0.81) | 0.43 (0.43–0.44) |
| uint32     | tput | uniform |  48 |   29.8 | 0.90 (0.90–0.93) | 0.54 (0.53–0.54) |
| uint32     | tput | uniform |  64 |   33.0 | 0.97 (0.97–0.97) | 0.62 (0.61–0.62) |
| uint32     | tput | uniform | 128 |   38.3 | 1.36 (1.36–1.36) | 1.00 (0.99–1.00) |

## End to end

Operation time against `devel`, output of [`tools/analyse.py`](tools/analyse.py). No build failed on an instance
`devel` finished, and no `result` differed from `devel` in any repeat.

### TACAS'24, instances where `devel` takes at least 1 ms

Geometric mean of the per-instance ratios:

| experiment           | n    | devel total s | devel-aa | exit16 | exit32 | count32 | post16 |
| -------------------- | ---- | ------------- | -------- | ------ | ------ | ------- | ------ |
| armc-incl            | 100  | 8.18          | 0.997    | 0.997  | 0.999  | 0.997   | 1.000  |
| b-smt                | 5    | 0.01          | 1.004    | 1.002  | 1.001  | 1.023   | 0.999  |
| email-filter         | 164  | 0.63          | 0.994    | 0.998  | 0.994  | 1.003   | 0.996  |
| lia-explicit         | 120  | 0.92          | 1.003    | 1.009  | 1.015  | 1.024   | 1.001  |
| lia-symbolic         | 98   | 0.78          | 0.993    | 0.994  | 0.995  | 1.013   | 0.990  |
| noodler-compl        | 1    | 0.00          | 0.970    | 1.004  | 1.005  | 0.993   | 0.968  |
| noodler-compl-big    | 134  | 2.41          | 1.000    | 1.001  | 1.005  | 1.010   | 0.997  |
| noodler-concat       | 272  | 6.46          | 1.002    | 1.002  | 1.000  | 1.001   | 0.999  |
| noodler-inter        | 983  | 5.28          | 0.995    | 1.000  | 0.996  | 1.005   | 0.997  |
| param-inter          | 76   | 14.79         | 0.995    | 1.003  | 0.998  | 1.004   | 0.997  |
| param-inter-variadic | 25   | 21.07         | 0.977    | 0.988  | 0.994  | 0.995   | 0.990  |
| param-union          | 56   | 0.13          | 1.007    | 1.006  | 1.008  | 1.010   | 1.013  |
| param-union-variadic | 153  | 14.50         | 0.997    | 0.997  | 0.998  | 0.997   | 0.997  |
| regexps-det-min      | 19   | 12.57         | 0.995    | 1.008  | 0.994  | 0.997   | 1.008  |
| **all**              | 2206 |               | 0.997    | 1.000  | 0.999  | 1.005   | 0.998  |

Ratio of the total times of the same instances:

| experiment           | n   | devel total s | devel-aa | exit16 | exit32 | count32 | post16 |
| -------------------- | --- | ------------- | -------- | ------ | ------ | ------- | ------ |
| armc-incl            | 100 | 8.18          | 0.986    | 0.986  | 0.986  | 0.998   | 0.985  |
| b-smt                | 5   | 0.01          | 1.005    | 1.004  | 1.001  | 1.030   | 0.999  |
| email-filter         | 164 | 0.63          | 1.003    | 1.000  | 1.004  | 1.002   | 0.998  |
| lia-explicit         | 120 | 0.92          | 1.003    | 1.002  | 1.005  | 1.009   | 0.998  |
| lia-symbolic         | 98  | 0.78          | 1.005    | 0.959  | 0.979  | 1.002   | 0.964  |
| noodler-compl        | 1   | 0.00          | 0.970    | 1.004  | 1.005  | 0.993   | 0.968  |
| noodler-compl-big    | 134 | 2.41          | 0.992    | 0.992  | 0.988  | 0.991   | 0.987  |
| noodler-concat       | 272 | 6.46          | 0.999    | 1.000  | 0.999  | 0.999   | 0.999  |
| noodler-inter        | 983 | 5.28          | 0.994    | 1.015  | 1.018  | 1.003   | 1.012  |
| param-inter          | 76  | 14.79         | 0.995    | 1.003  | 1.002  | 1.015   | 1.001  |
| param-inter-variadic | 25  | 21.07         | 0.972    | 0.974  | 0.980  | 0.978   | 0.972  |
| param-union          | 56  | 0.13          | 1.007    | 1.006  | 1.010  | 1.010   | 1.016  |
| param-union-variadic | 153 | 14.50         | 0.997    | 0.997  | 0.994  | 0.995   | 0.996  |
| regexps-det-min      | 19  | 12.57         | 1.007    | 1.015  | 1.010  | 1.003   | 1.006  |

The baseline probe failed, so every build skipped: `param-diff` 80 (ERR255, memory), `param-inter-variadic` 155
(137 ERR255, 18 TO), `regexps-det-min` 27 (19 ERR255, 8 TO). `regexps-det-min` prints no `result`; its 25 measured
instances were not compared.

### NFT programs, seed 2, instances where `devel` takes at least 1 µs

Geometric mean of the per-instance ratios:

| experiment                  | n    | devel total s | devel-aa | exit16 | exit32 | count32 | post16 |
| --------------------------- | ---- | ------------- | -------- | ------ | ------ | ------- | ------ |
| nft-apply-language          | 400  | 23.63         | 1.003    | 0.998  | 1.014  | 1.019   | 1.002  |
| nft-apply-language-backward | 400  | 1.88          | 0.999    | 1.021  | 1.031  | 1.031   | 1.026  |
| nft-apply-literal           | 400  | 0.01          | 1.001    | 0.979  | 0.984  | 1.011   | 0.970  |
| nft-compose-pair            | 400  | 0.32          | 0.999    | 0.998  | 1.000  | 1.008   | 0.995  |
| nft-length-formula-1-0      | 168  | 3.48          | 1.005    | 0.986  | 0.991  | 0.998   | 0.988  |
| nft-project                 | 400  | 2.61          | 1.000    | 1.005  | 0.999  | 1.008   | 1.002  |
| **all**                     | 2168 |               | 1.001    | 0.999  | 1.004  | 1.014   | 0.998  |

Ratio of the total times of the same instances:

| experiment                  | n   | devel total s | devel-aa | exit16 | exit32 | count32 | post16 |
| --------------------------- | --- | ------------- | -------- | ------ | ------ | ------- | ------ |
| nft-apply-language          | 400 | 23.63         | 1.006    | 0.996  | 1.013  | 1.031   | 1.005  |
| nft-apply-language-backward | 400 | 1.88          | 1.000    | 1.022  | 1.024  | 1.021   | 1.025  |
| nft-apply-literal           | 400 | 0.01          | 0.997    | 0.966  | 0.974  | 1.009   | 0.960  |
| nft-compose-pair            | 400 | 0.32          | 0.982    | 0.989  | 1.003  | 1.025   | 1.028  |
| nft-length-formula-1-0      | 168 | 3.48          | 0.994    | 1.006  | 1.006  | 1.005   | 0.998  |
| nft-project                 | 400 | 2.61          | 0.999    | 0.997  | 0.994  | 0.996   | 1.020  |

### NFT programs, seed 3, instances where `devel` takes at least 1 µs

Geometric mean of the per-instance ratios:

| experiment                  | n    | devel total s | devel-aa | exit16 | post4 | post8 | post16 |
| --------------------------- | ---- | ------------- | -------- | ------ | ----- | ----- | ------ |
| nft-apply-language          | 400  | 33.72         | 0.999    | 0.999  | 0.999 | 1.001 | 1.004  |
| nft-apply-language-backward | 400  | 2.04          | 1.000    | 1.023  | 1.020 | 1.021 | 1.022  |
| nft-apply-literal           | 400  | 0.01          | 1.000    | 0.976  | 0.971 | 0.970 | 0.970  |
| nft-compose-pair            | 400  | 3.81          | 0.999    | 0.998  | 0.995 | 0.996 | 0.997  |
| nft-length-formula-1-0      | 168  | 3.50          | 1.003    | 0.999  | 1.003 | 0.999 | 1.004  |
| nft-project                 | 400  | 0.54          | 1.003    | 0.998  | 1.001 | 0.998 | 0.999  |
| **all**                     | 2168 |               | 1.000    | 0.999  | 0.998 | 0.997 | 0.999  |

Ratio of the total times of the same instances:

| experiment                  | n   | devel total s | devel-aa | exit16 | post4 | post8 | post16 |
| --------------------------- | --- | ------------- | -------- | ------ | ----- | ----- | ------ |
| nft-apply-language          | 400 | 33.72         | 0.988    | 0.989  | 0.987 | 0.981 | 0.983  |
| nft-apply-language-backward | 400 | 2.04          | 1.000    | 1.021  | 1.020 | 1.022 | 1.018  |
| nft-apply-literal           | 400 | 0.01          | 0.998    | 0.958  | 0.948 | 0.948 | 0.945  |
| nft-compose-pair            | 400 | 3.81          | 0.995    | 0.986  | 1.002 | 0.984 | 0.982  |
| nft-length-formula-1-0      | 168 | 3.50          | 1.002    | 1.000  | 1.007 | 1.000 | 1.002  |
| nft-project                 | 400 | 0.54          | 1.015    | 0.982  | 0.989 | 0.978 | 1.174  |

The `nft-project` total of `post16` in the seed 3 run (1.174) comes from one instance
(`...htmlUnescape-toLower-smt2_reverse_28`, 0.19 s for `devel`, 0.29 s for all three repeats of `post16`). Rerun
three times each afterwards on one core, `devel`, `post16`, `post8` and `exit16` all took 0.187–0.192 s: the
repeats had been disturbed. Without it, the `post16` total ratio is 0.998.
