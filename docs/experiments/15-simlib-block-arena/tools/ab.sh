#!/usr/bin/env bash
# usage: ab.sh <label> — rebuild libmata + probe, time graphemic reduce, append to .tmp/ab-times.txt
set -e
cd ~/projects/mata/.workspaces/simlib-803
label="$1"
cmake --build .tmp/build --parallel 8 --target libmata > .tmp/build-ab.log 2>&1
H=~/projects/automata-lib-bench/harnesses/automata-program-parser/src/cpp
c++ -std=c++23 -O3 -DNDEBUG -g -fno-omit-frame-pointer -I.tmp/build/include -Iinclude -I$H -I~/projects/automata-lib-bench/cc-programs -c ~/projects/automata-lib-bench/cc-programs/nft-project.cc -o .tmp/nft-project.o
c++ .tmp/nft-project.o .tmp/build/src/libmata.a -L/nix/store/0xv35fl53r5j8l99wcxqy417bx98ldn1-pcre2-10.49/lib -lpcre2-8 -lpthread -o .tmp/nft-project
IN=~/projects/automata-lib-bench/.workspaces/nft-ab/benchmarks/nfa-bench/benchmarks/nft/sms2fr/projection/graphemic.mata
for i in 1 2; do
  /usr/bin/time -f "%e %M" .tmp/nft-project --keep=1 --then=reduce $IN > /dev/null 2>.tmp/t.err
  echo "$label run$i $(cat .tmp/t.err)" >> .tmp/ab-times.txt
done
tail -2 .tmp/ab-times.txt
