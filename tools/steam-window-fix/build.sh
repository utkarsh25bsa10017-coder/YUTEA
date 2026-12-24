#!/usr/bin/env bash
# Rebuild version.dll (only needed after changing version.c). The built file
# is kept in the repository so building YUTEA needs nothing but Rust.
#   brew install mingw-w64
set -euo pipefail
cd "$(dirname "$0")"
x86_64-w64-mingw32-gcc -shared -Os -s -Wall -Wextra -Wno-cast-function-type \
  -fno-builtin -fno-tree-loop-distribute-patterns -nostdlib -Wl,--entry,DllMain -Wl,--no-insert-timestamp \
  -o version.dll version.c version.def -lkernel32
ls -l version.dll
