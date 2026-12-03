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

log "Mở '$target' (rootless)... log: $logf"
# Rootless: chạy thẳng, mỗi app một cửa sổ Mac. KHÔNG dùng explorer /desktop.
exec "$WINE" "$target" "$@" >>"$logf" 2>&1
