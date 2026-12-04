#!/usr/bin/env bash
# Chạy dxtest qua DBox (scripts/run-desktop.sh) theo nhiều cấu hình, in kết quả gọn.
# Dùng: run-matrix.sh [giây mỗi lần] [cấu hình...]
#   cấu hình dạng  exe:api:mode   vd  dxtest32.exe:d3d9:window
# Biến môi trường được truyền cho Wine (vd WINE_D3D_CONFIG=renderer=vulkan).
cd "$(dirname "$0")/../.."
SECS="${1:-8}"; shift || true
CASES=("$@")
[ ${#CASES[@]} -eq 0 ] && CASES=(dxtest.exe:d3d9:window dxtest32.exe:d3d9:window dxtest.exe:d3d11:window dxtest32.exe:d3d11:window)
for c in "${CASES[@]}"; do
  IFS=: read -r exe api mode <<<"$c"
  # Ghi log vào ổ C: ảo (DBox gỡ ổ Z: trỏ tới cả ổ cứng Mac).
  wlog="C:\\users\\Public\\dx-${exe%.exe}-$api-$mode.log"
  log="$PWD/runtime/prefix/drive_c/users/Public/dx-${exe%.exe}-$api-$mode.log"; rm -f "$log"
  timeout $((SECS + 25)) bash scripts/run-desktop.sh "$PWD/tests/dx/$exe" "$api" --mode "$mode" --seconds "$SECS" --tris "${TRIS:-5000}" --log "$wlog" >/dev/null 2>&1 &
  # Trong lúc chạy: ghi lại cửa sổ của dxtest (vị trí/cỡ) để xem DBox xử lý thế nào.
  sleep $((SECS / 2 + 3))
  P=$(ps -axo pid=,comm= | awk '/dxtest/{print $1}' | head -1)
  win=$([ -n "$P" ] && /tmp/axctl list "$P" 2>/dev/null | head -1)
  wait
  sleep 1
  printf '%-14s %-6s %-10s | %s\n' "$exe" "$api" "$mode" "$(grep -E '^KET QUA|^LOI' "$log" 2>/dev/null | head -1 || echo 'KHÔNG CÓ LOG')"
  printf '%-33s | %s\n' "" "$(grep -E '^GPU' "$log" 2>/dev/null | head -1)"
  printf '%-33s | cửa sổ: %s\n' "" "${win:-không thấy}"
done
