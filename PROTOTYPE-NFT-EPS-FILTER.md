# Prototype branch: OpenFST-style ε-filter in the fast NFT composition

> **Remove this file before merging into `devel`.** It only describes the prototype branch
> `proto/nft-compose-eps-filter`. If the change is merged, also turn the `MATA_NFT_EPS_FILTER` switch in
> `src/nft/composition.cc` into the default or an explicit parameter, and drop its `PROTOTYPE` comments.

## What the branch changes

mata's fast composition already has Mohri's ε-filter (`EpsilonFilterMode`), but reorders only silent one-sided moves.
This branch also reorders the non-silent ones, the waiting rounds `x:ε` of the left operand against `ε:y` of the right
one, as OpenFST's default composition does. The result keeps the relation and drops interleaved words that differ only
in the order of those moves. The change is off by default; it is switched on at run time:

```sh
MATA_NFT_EPS_FILTER=nonsilent <program using mata>
```

## Results and how to reproduce them

Measurements, equivalence checks against OpenFST, the unit tests it affects, and a one-command reproduction
(`reproduce.sh`) are in the AI hub (VeriFIT/ai-slop-hub, private to the group):

- Experiment: [`projects/mata/openfst-vs-mata-transducers/runs/2026-12-12-eps-filter-prototype/`][run]
- Background analysis, OpenFST vs mata on transducers: [`projects/mata/openfst-vs-mata-transducers/`][folder]

In short, on a sample of nfa-bench `benchmarks/nft`: composition results become pair-language equivalent to
OpenFST's with OpenFST's number of states, composition of pairs takes 81.6 s → 65.9 s in total and of sequences
53.2 s → 27.9 s (Kleenex 0.28×, omorfi 0.59×), and apply is unchanged. The nftintv test "operations on the alphabet
partition agree with widening on random NFTs" fails with the switch on, because it compares compositions by
interleaved words (`nft::are_equivalent`).

To measure a change to this branch, run the hub's script from its run folder on your checkout:

```sh
export MATA_SRC=<path to this checkout>
./reproduce.sh build    # builds this checkout, OpenFST and the drivers into ./work
./reproduce.sh bench    # timings and equivalence checks -> work/run/proto_summary.txt
```

[run]: https://github.com/VeriFIT/ai-slop-hub/tree/main/projects/mata/openfst-vs-mata-transducers/runs/2026-12-12-eps-filter-prototype
[folder]: https://github.com/VeriFIT/ai-slop-hub/tree/main/projects/mata/openfst-vs-mata-transducers
