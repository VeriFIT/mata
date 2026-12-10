---
id: EXP-14
title: Key fast composition by pairs after synchronization
status: rejected
date: 2026-12-10
base: a4eabe4e2582ed0e21a62c7e883a528bbf5c0d43 (devel)
related: ["#813", "PR #1198"]
tags: [nft, composition, state-interning, synchronization]
---

# EXP-14: Key fast composition by pairs after synchronization

## Question

Can projected fast composition reduce duplicate configurations by choosing between state pairs on the synchronization
levels and pairs immediately after them, using whichever product has the smaller static bound?

## What was tried

[`rejected.patch`](rejected.patch) counts states on the synchronization levels and on the following levels. When the
latter product is smaller, `copy_transition()` synchronizes as soon as a copied transition reaches the synchronization
level, rather than first interning the pair on that level. It includes an identity regression and a randomized test
that clones states on either side of synchronization.

The patch is `git format-patch` output for the ported commit `19615991f0342154bd173ca1ad815a5270aedc9e` against the
base above; apply it with `git am rejected.patch`. The original donor was
`02b8b2d1d7dcee969ef3291f1718392f7dc114a1`, based on `d01a9003b3f90e13327aff1f3c83a6acf94590a2`.

## Method

Build the candidate in Release and run its two new test cases on the recorded base. The identity test compares the
relation and result size for an explicit or jumping identity on either side of a transducer. The differential test
compares the relation after cloning states before or after synchronization, in every jump mode. No performance
measurement was run because the semantic checks fail.

## Results

| test                                                                                          | assertions | result              |
| --------------------------------------------------------------------------------------------- | ---------: | ------------------- |
| `mata::nft::algorithms::compose_fast() reads jump transitions`                                |         83 | 81 passed, 2 failed |
| `mata::nft differential: the fast composition keys the synchronization either way --abortx 1` |         49 | 48 passed, 1 failed |

Both jump-mode identity compositions have relation mismatches. The fail-fast differential run rejects seed 16 under
`JumpMode::AppendDontCares`: cloning states on the synchronization levels changes the relation. Other failures from an
earlier non-fail-fast run included invalid result levels and backward transitions.

The shortcut is invalid when levels remain after synchronization. It reconnects the transition entering
synchronization directly to the targets of the synchronized transitions, but does not preserve the separate
transition out of synchronization that the ordinary projected path emits. The old reconnection case is valid only
because neither operand has levels after synchronization there. Changing its target level or enabling the existing
vanishing path did not make the differential test pass, so those attempted repairs are not part of the archived patch.

## Reproducing

Create a candidate checkout at the recorded base, apply the patch, and build the tests:

```sh
git worktree add .workspaces/exp-14 a4eabe4e2582ed0e21a62c7e883a528bbf5c0d43
cd .workspaces/exp-14
git am ../../docs/experiments/14-fast-compose-post-sync-key/rejected.patch
nix develop --command just cpp build release
cmake --build build/release/g++ --parallel 6 --target tests
```

Run the completed identity check:

```sh
build/release/g++/tests/tests "mata::nft::algorithms::compose_fast() reads jump transitions"
```

It prints `assertions: 83 | 81 passed | 2 failed`. Run the cheap fail-fast differential reproduction:

```sh
build/release/g++/tests/tests \
  "mata::nft differential: the fast composition keys the synchronization either way" --abortx 1
```

It prints `assertions: 49 | 48 passed | 1 failed` and reports seed 16 in jump mode 2. A full differential run was
also attempted, but was stopped after 120 seconds while failures were still being reported; no total failure count or
timing result is claimed.

## Conclusion

Rejected on semantic grounds. A correct optimization must retain both kept transitions around a projected
synchronization and preserve jump-cursor levels; it cannot use this direct reconnection as a key-changing shortcut.
PR #1198 instead shares round-end states by their continuation without removing a required transition. Revisit only
with a different configuration representation whose equivalence proof covers arbitrary levels, EPSILON, DONT_CARE,
and long jumps in all jump modes. The differential assertions must remain unchanged.

## Side findings

The identity example is not a sufficient oracle: its explicit no-jump cases can pass while the corresponding jumping
identities and randomized relations fail.
