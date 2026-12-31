#!/bin/sh
# The UIKit touch sampler is independent of UIKit; keep its velocity math
# covered in the normal Linux pipeline as well as native iOS builds.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -O2 ios/tests/scroll_velocity.c -lm -o "$work/velocity-test"
"$work/velocity-test"
