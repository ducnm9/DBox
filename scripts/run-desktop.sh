#!/usr/bin/env bash
# Mở một app Windows thành CỬA SỔ MAC RIÊNG (chế độ rootless).
# (Desktop ảo Wine không vẽ được nền trên macOS mới nên DBox dùng rootless.)
# Dùng: run-desktop.sh                       -> mở File Manager (My Computer)
#       run-desktop.sh notepad               -> mở app built-in
#       run-desktop.sh "/path/to/app.exe" .. -> chạy 1 .exe
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy setup-wine.sh và create-prefix.sh trước."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."

# Tăng tốc đồ họa nếu backend GPTK có D3DMetal.
if [[ "$WINE_BACKEND" == "gptk" ]]; then
  export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-d3d9,d3d10core,d3d11,dxgi=n}"
fi

target="${1:-winefile}"   # mặc định: File Manager (My Computer)
ts="$(date +%Y%m%d-%H%M%S)"
logf="$LOG_DIR/run-$ts.log"
shift || true

# Desktop ảo Wine phải TẮT: nếu bật, Wine không vẽ được nền trên macOS nhưng vẫn vẽ taskbar
# riêng của nó (nút "Start") lơ lửng ở mép dưới màn hình, ngoài khung DBox. Thiết lập này
# có thể bị ghi lại khi chạy `explorer /desktop=...`, nên kiểm tra mỗi lần (đọc file: nhanh).
if grep -A3 '^\[Software\\\\Wine\\\\Explorer\]' "$WINEPREFIX/user.reg" 2>/dev/null | grep -q '^"Desktop"='; then
  warn "Gỡ thiết lập desktop ảo của Wine (gây taskbar Wine lơ lửng ngoài DBox)."
  WINEDEBUG=-all "$WINE" reg delete 'HKCU\Software\Wine\Explorer' /v Desktop /f >/dev/null 2>&1 || true
fi

# Rootless: chạy thẳng, mỗi app một cửa sổ Mac. KHÔNG dùng explorer /desktop.
if [[ "${DBOX_CAPTURE:-}" == 1 ]]; then
  # DBox tự đọc đầu ra (ghi log, tìm lỗi, theo dõi mã thoát): gộp stderr vào stdout.
  exec "$WINE" "$target" "$@" 2>&1
fi
log "Mở '$target' (rootless)... log: $logf"
exec "$WINE" "$target" "$@" >>"$logf" 2>&1
