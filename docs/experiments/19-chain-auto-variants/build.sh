#!/usr/bin/env bash
# build.sh <variant|base> <output binary>
# Builds chain-timing against the release libmata of $MATA_BUILD (default: build/release/g++ of the checkout in
#  $MATA_ROOT), with src/nft/chain.cc replaced by the variant's patched copy. Run from `nix develop` of Mata.
# Optional: $MIMALLOC, the path of libmimalloc.a to link (the measurements link it).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
variant=$1
output=$2
root=${MATA_ROOT:?set MATA_ROOT to the Mata checkout at the recorded base}
build=${MATA_BUILD:-$root/build/release/g++}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$build/src/libmata.a" "$work/libmata.a"
if [[ $variant != base ]]; then
	git -C "$root" show HEAD:src/nft/chain.cc > "$work/chain.cc"
	patch --quiet "$work/chain.cc" "$here/$variant.patch"
	# The compile command CMake recorded for chain.cc, with only the source and output swapped.
	command=$(python3 - "$build/compile_commands.json" <<'EOF'
import json, sys
entry = next(e for e in json.load(open(sys.argv[1])) if e["file"].endswith("src/nft/chain.cc"))
print(entry["directory"] + "\t" + entry["command"] + "\t" + entry["output"] if "output" in entry
      else entry["directory"] + "\t" + entry["command"] + "\t")
EOF
	)
	directory=${command%%$'\t'*}
	rest=${command#*$'\t'}
	compile=${rest%$'\t'*}
	object=$(sed -nE 's/.* -o ([^ ]+) .*/\1/p' <<< "$compile")
	compile=${compile/ -o $object / -o $work/chain.cc.o }
	compile=${compile/ -c $root\/src\/nft\/chain.cc/ -c $work\/chain.cc}
	# chain.cc includes its private header by a path relative to its own directory.
	compile="$compile -iquote $root/src/nft"
	(cd "$directory" && eval "$compile")
	# The archive member is named after the object file, chain.cc.o.
	(cd "$work" && ar r libmata.a chain.cc.o)
fi
extra=$(find "$build" -name '*.a' ! -name libmata.a | tr '\n' ' ')
# shellcheck disable=SC2086
"${CXX:-g++}" -std=gnu++23 -O3 -DNDEBUG -I "$root/include" -I "$build/include" -I "$root/3rdparty/simlib/include" \
	-I "$root/3rdparty/cudd/include" "$here/chain-timing.cc" -o "$output" "$work/libmata.a" $extra \
	${MIMALLOC:+$MIMALLOC} -lpthread -lrt -latomic
