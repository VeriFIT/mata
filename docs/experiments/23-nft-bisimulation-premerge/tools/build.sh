#!/usr/bin/env bash
# Builds <out>/base and <out>/candidate: reduce-probe linked against the release libmata.a of the base, the candidate
#  with the patched src/nft/operations.cc compiled by the exact command of compile_commands.json in front of it.
# usage (repository root, inside nix develop): build.sh <out-dir>   env: BUILD (default build/release/g++)
set -euo pipefail
EXP=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(pwd)
BUILD=$(cd "${BUILD:-build/release/g++}" && pwd)
OUT=$(mkdir -p "$1" && cd "$1" && pwd)
T=$(mktemp -d)
cp src/nft/operations.cc "$T/operations.cc"
(cd "$T" && patch --quiet --strip=3 < "$EXP/nft-bisimulation-premerge.patch")
# The compile command of the base TU, with the patched copy as source and the overlay object as output.
python3 - "$BUILD/compile_commands.json" "$ROOT/src/nft/operations.cc" "$T/operations.cc" "$OUT/operations.o" <<'PY'
import json, shlex, subprocess, sys
commands, original, source, output = sys.argv[1:]
entry = next(c for c in json.load(open(commands)) if c["file"] == original)
args = shlex.split(entry["command"])
args[args.index(original)] = source
args[args.index("-o") + 1] = output
subprocess.run([*args, "-iquote", original.rsplit("/", 1)[0]], cwd=entry["directory"], check=True)
PY
mimalloc=$(grep --only-matching '[^ ]*libmimalloc[^ ]*\.a' "$BUILD/tests/CMakeFiles/tests.dir/link.txt" | head -1)
mapfile -t archives < <(find "$BUILD" -name '*.a' ! -name libmata.a ! -iname 'libCatch2*' -type f | sort)
libs=("$BUILD/src/libmata.a" "${archives[@]}" ${mimalloc:+"$mimalloc"} -lpthread -latomic)
g++ -std=gnu++23 -O3 -DNDEBUG -Iinclude -I"$BUILD/include" -I3rdparty/simlib/include \
	-c "$EXP/tools/reduce-probe.cc" -o "$T/reduce-probe.o"
g++ "$T/reduce-probe.o" "${libs[@]}" -o "$OUT/base"
g++ "$T/reduce-probe.o" "$OUT/operations.o" "${libs[@]}" -o "$OUT/candidate"
rm -r "$T"
