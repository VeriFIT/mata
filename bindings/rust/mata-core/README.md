# mata-core

An experimental Rust implementation of Mata's native automata algorithms. `mata-core` itself does not link
libmata. It is not a replacement for the existing C++ library, C ABI, or Rust bindings.

The port follows libmata's algorithms and state numbering. Some storage and implementation choices differ; timings
measure the two implementations, not the programming languages in isolation.

The NFA holds a `Delta` of `StatePost`s sorted by symbol, with two targets stored inline per post. Sparse sets
hold the initial and final states. The NFT adds tape levels and supports jump transitions.

## Measuring against libmata

`mata-core-bench` checks and times the Rust and libmata operations in one process with mimalloc. Each sample
gets a fresh copy of the input. Parsing, preparation, result comparison and destruction are outside the timed
region. The optional second C++ sample is a noise control.

```sh
cd bindings/rust
cargo build --profile bench-native --package mata-core-bench
cd mata-core-bench
scripts/bench.py corpus --alb "$ALB_ROOT" --out corpus
scripts/measure.sh ../target/bench-native/mata-core-bench corpus results determinize
scripts/bench.py report --summary results/time-determinize.jsonl
```

`mata-core-bench list` names the operations. `MATA_DIR` points the build at an installed libmata instead
of building one (see `mata-sys`); the bench links the static mimalloc from `MIMALLOC_LIB_DIR` or `pkg-config`.

Coverage includes explicit and interval NFAs and NFTs, ranked tree automata and transducers, string replacement
and noodlification, and supporting alphabets and utility containers. Operations include determinization,
minimization, reduction, composition, language queries, projection, application, and printing.
`ops::mata_parser` reads numeric or named explicit NFAs and NFTs, and mintermizes bit-vector NFAs sharing a
document. Test a `.mata` input directly with `mata-core-bench parse nfa FILE.mata --control` (also `nft`,
`numeric-nfa`, `numeric-nft`).

`ops::mata_parser_stages` exposes parsing, shared mintermization and construction with caller state maps.
`ops::regex::re2` reads RE2 patterns with libmata's options. Compare a corpus with
`mata-core-bench regex-parse FILE.tsv --control`.

The existing bindings and C++ ABI are outside `mata-core`.
