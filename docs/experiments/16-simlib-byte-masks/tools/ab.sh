#!/usr/bin/env bash
# usage: ab.sh <label> [input.mata] — rebuild libmata + probe of a Mata checkout into its .tmp/nft-project-<label>,
# time reduce twice, append to its .tmp/ab-times.txt
# Environment: MATA_ROOT (Mata checkout to build, with a configured .tmp/build; default: the one holding this script);
# ALB_ROOT (automata-lib-bench checkout with the nfa-bench and automata-program-parser submodules; default: the first
# automata-lib-bench directory found next to the checkout holding this script or above it).
set -e
script_repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
if [ -z "$ALB_ROOT" ]; then
  for d in "$script_repo/.." "$script_repo/../.." "$script_repo/../../.."; do
    if [ -d "$d/automata-lib-bench" ]; then ALB_ROOT="$(cd "$d/automata-lib-bench" && pwd)"; break; fi
  done
fi
cd "${MATA_ROOT:-$script_repo}"
label="$1"
IN="${2:-$ALB_ROOT/benchmarks/nfa-bench/benchmarks/nft/sms2fr/projection/graphemic.mata}"
if [ ! -f "$IN" ]; then
  echo "input '$IN' not found; set ALB_ROOT or pass the input explicitly" >&2
  exit 1
fi
cmake --build .tmp/build --parallel 8 --target libmata > .tmp/build-ab.log 2>&1
H="$ALB_ROOT/harnesses/automata-program-parser/src/cpp"
c++ -std=c++23 -O3 -DNDEBUG -g -fno-omit-frame-pointer -I.tmp/build/include -Iinclude -I"$H" -I"$ALB_ROOT/cc-programs" -c "$ALB_ROOT/cc-programs/nft-project.cc" -o .tmp/nft-project.o
# locate pcre2 the dev shell installed (any nix store build works for linking)
if [ -z "$PCRE2_LIB" ]; then
  for d in /nix/store/*-pcre2-*/lib; do [ -f "$d/libpcre2-8.so" ] && PCRE2_LIB="$d" && break; done
fi
c++ .tmp/nft-project.o .tmp/build/src/libmata.a -L"$PCRE2_LIB" -lpcre2-8 -lpthread -o ".tmp/nft-project-$label"
for i in 1 2; do
  # -o keeps timing separate from anything the binary prints to stderr
  /usr/bin/time -o .tmp/t.time -f "%e %M" ".tmp/nft-project-$label" --keep=1 --then=reduce "$IN" > /dev/null
  echo "$label run$i $(cat .tmp/t.time)" >> .tmp/ab-times.txt
done
tail -2 .tmp/ab-times.txt
