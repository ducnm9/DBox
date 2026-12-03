#!/usr/bin/env bash
# Mở desktop Windows ảo (giống trong video demo).
# Dùng: run-desktop.sh            -> mở nguyên desktop Windows
#       run-desktop.sh winefile   -> mở trình quản lý file Windows
#       run-desktop.sh /path/to/app.exe [args...] -> chạy 1 app .exe trong desktop
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy setup-wine.sh và create-prefix.sh trước."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."

# Tùy chọn tăng tốc đồ họa nếu backend GPTK có D3DMetal.
if [[ "$WINE_BACKEND" == "gptk" ]]; then
  export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-d3d9,d3d10core,d3d11,dxgi=n}"
  export DXMT_METAL_HUD="${DXMT_METAL_HUD:-0}"
fi

target="${1:-__desktop__}"
ts="$(date +%Y%m%d-%H%M%S)"
logf="$LOG_DIR/run-$ts.log"

log "Khởi động desktop Windows ($WIN_DESKTOP_RES)... log: $logf"

if [[ "$target" == "__desktop__" ]]; then
  # explorer /desktop dựng màn hình Windows ảo và chạy shell mặc định.
  exec "$WINE" explorer "/desktop=Shell,$WIN_DESKTOP_RES" \
    >>"$logf" 2>&1
elif [[ "$target" == "winefile" ]]; then
  exec "$WINE" explorer "/desktop=Shell,$WIN_DESKTOP_RES" winefile \
    >>"$logf" 2>&1
else
  # Chạy một .exe cụ thể bên trong desktop ảo.
  [[ -e "$target" ]] || warn "Không thấy file: $target (vẫn thử chạy, có thể là đường dẫn Windows)"
  shift || true
  exec "$WINE" explorer "/desktop=Shell,$WIN_DESKTOP_RES" "$target" "$@" \
    >>"$logf" 2>&1
fi
