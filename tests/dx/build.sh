#!/usr/bin/env bash
# Build dxtest.exe (64-bit) and dxtest32.exe (32-bit, like most old games).
# Requires: brew install mingw-w64
set -euo pipefail
cd "$(dirname "$0")"
FLAGS=(-O2 -mwindows -Wall)
LIBS=(-ld3d9 -ld3d11 -ldxgi -ld3dcompiler -ldxguid -luuid -luser32 -lgdi32 -lm)
x86_64-w64-mingw32-gcc "${FLAGS[@]}" -o dxtest.exe dxtest.c "${LIBS[@]}"
i686-w64-mingw32-gcc "${FLAGS[@]}" -o dxtest32.exe dxtest.c "${LIBS[@]}"
ls -la dxtest.exe dxtest32.exe
