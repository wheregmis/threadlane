#!/usr/bin/env bash
# Compare two representative native C builds under unbounded and budgeted compiler fan-out.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
cores=$(getconf _NPROCESSORS_ONLN)
budget=$((cores / 4)); ((budget > 0)) || budget=1
for n in a b; do
  mkdir "$root/$n"
  for i in $(seq 1 24); do
    printf '#include <math.h>\ndouble fixture_%s(double x) { for(int i=0;i<100;i++) x=sin(x+i); return x; }\n' "$i" > "$root/$n/$i.c"
  done
  printf 'all: $(patsubst %%.c,%%.o,$(wildcard *.c))\n%%.o: %%.c\n\t$(CC) -O2 -c $< -o $@\n' > "$root/$n/Makefile"
done
run() {
  local name=$1 per_agent=$2
  rm -f "$root"/{a,b}/*.o
  echo "$name: two builds, $per_agent jobs per agent"
  time (MAKEFLAGS="-j$per_agent" make -s -C "$root/a" & a=$!; MAKEFLAGS="-j$per_agent" make -s -C "$root/b" & b=$!; wait "$a"; wait "$b")
  test "$(find "$root" -name '*.o' | wc -l | tr -d ' ')" = 48
}
run 'Slot only' "$cores"
run 'Interactive budget' "$budget"
