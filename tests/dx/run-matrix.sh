#!/usr/bin/env bash
# Run dxtest through DBox (scripts/run-desktop.sh) in several configurations and print compact results.
# Usage: run-matrix.sh [seconds per run] [config...]
#   a config has the form  exe:api:mode   e.g.  dxtest32.exe:d3d9:window
# Environment variables are passed through to Wine (e.g. WINE_D3D_CONFIG=renderer=vulkan).
cd "$(dirname "$0")/../.."
SECS="${1:-8}"; shift || true
CASES=("$@")
[ ${#CASES[@]} -eq 0 ] && CASES=(dxtest.exe:d3d9:window dxtest32.exe:d3d9:window dxtest.exe:d3d11:window dxtest32.exe:d3d11:window)
for c in "${CASES[@]}"; do
  IFS=: read -r exe api mode <<<"$c"
  # Write the log into the virtual C: drive (DBox removes the Z: drive that points at the whole Mac disk).
  wlog="C:\\users\\Public\\dx-${exe%.exe}-$api-$mode.log"
  log="$PWD/runtime/prefix/drive_c/users/Public/dx-${exe%.exe}-$api-$mode.log"; rm -f "$log"
  timeout $((SECS + 25)) bash scripts/run-desktop.sh "$PWD/tests/dx/$exe" "$api" --mode "$mode" --seconds "$SECS" --tris "${TRIS:-5000}" --log "$wlog" >/dev/null 2>&1 &
  # While running: record dxtest's window (position/size) to see how DBox handles it.
  sleep $((SECS / 2 + 3))
  P=$(ps -axo pid=,comm= | awk '/dxtest/{print $1}' | head -1)
  win=$([ -n "$P" ] && /tmp/axctl list "$P" 2>/dev/null | head -1)
  wait
  sleep 1
  printf '%-14s %-6s %-10s | %s\n' "$exe" "$api" "$mode" "$(grep -E '^KET QUA|^LOI' "$log" 2>/dev/null | head -1 || echo 'KHÔNG CÓ LOG')"
  printf '%-33s | %s\n' "" "$(grep -E '^GPU' "$log" 2>/dev/null | head -1)"
  printf '%-33s | cửa sổ: %s\n' "" "${win:-không thấy}"
done
