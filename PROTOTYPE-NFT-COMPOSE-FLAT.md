# Prototype branch: flat pair-arc composition of NFTs

> **Remove this file before merging into `devel`.** It only describes the prototype branch `proto/nft-compose-flat`,
> which is based on `proto/nft-compose-eps-filter` (see `PROTOTYPE-NFT-EPS-FILTER.md`, also to be removed).

## What the branch adds

`include/mata/nft/flat.hh` and `src/nft/flat.cc`: `FlatNft`, a two-level NFT stored as pair arcs (input, output,
target) in CSR form, one offset table and three parallel arrays, with conversions from and to `Nft`; a composition on
it with the sequence ε-filter; and `identity()`, `project_output()` and `apply()` for the image of an NFA. The tests
are in `tests/nft/nft-flat.cc`.

For a like-for-like comparison with `nfa::intersection`, `compose()` takes `ComposeOptions{.trim = false}` (the result
then holds every reachable product state, as mata's intersection does), returns an empty result at once when an
operand has no initial or final state (as `nfa::intersection` does), and does no work proportional to the operands
before exploring. `identity()` marks its arcs `ArcOrder::Both`, so composing identities sorts nothing.

Nothing else in mata calls this code: `nft::compose()` and `Nft::apply()` are unchanged. The experiment measures how
fast composition and application can be when the operands and the result are flat, against OpenFST, mata, and mata
with the ε-filter prototype.

## Results and how to reproduce them

The measurements, equivalence checks and a one-command reproduction (`reproduce.sh`) are in the AI hub
(VeriFIT/ai-slop-hub, private to the group), folder
`projects/mata/openfst-vs-mata-transducers/runs/2026-12-14-flat-composition/`.

To measure a change to this branch, run the hub's script from that folder on your checkout:

```sh
export MATA_SRC=<path to this checkout>
./reproduce.sh build
./reproduce.sh bench    # transducer timings -> work/run/flat_summary.txt
./reproduce.sh nfa      # NFA intersection timings -> work/run/nfa_flat_summary.txt
./reproduce.sh apples   # like-for-like NFA intersection -> work/run/nfa_apples_summary.txt
```
