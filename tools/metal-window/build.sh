#!/usr/bin/env bash
# Rebuild yuteamd.so (only needed after changing yuteamd.m). The built file is
# kept in the repository. Intel code: Wine for the Mac runs under Rosetta.
set -euo pipefail
cd "$(dirname "$0")"
clang -arch x86_64 -mmacosx-version-min=13.0 -dynamiclib -Os -Wall -Wextra \
  -fno-objc-arc -fvisibility=hidden -install_name @rpath/yuteamd.so \
  -framework AppKit -framework Metal -framework QuartzCore \
  -o yuteamd.so yuteamd.m
strip -x yuteamd.so
codesign --force -s - yuteamd.so
nm -gU yuteamd.so
