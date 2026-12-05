#!/usr/bin/env bash
# Build crashtest.exe (64-bit) and crashtest32.exe (32-bit). Requires: brew install mingw-w64
set -euo pipefail
cd "$(dirname "$0")"
x86_64-w64-mingw32-gcc -O1 -mwindows -o crashtest.exe crashtest.c -luser32 -lgdi32
i686-w64-mingw32-gcc -O1 -mwindows -o crashtest32.exe crashtest.c -luser32 -lgdi32
ls -la crashtest.exe crashtest32.exe
