#!/usr/bin/env bash
# Shared configuration for all macOS_win scripts.
# Source this file: . "$(dirname "$0")/config.sh"

set -euo pipefail

# ---- Identity --------------------------------------------------------------
APP_NAME="${APP_NAME:-DBox}"               # tên app / bundle
WIN_DESKTOP_RES="${WIN_DESKTOP_RES:-1280x800}"  # kích thước desktop Windows ảo
WIN_VERSION="${WIN_VERSION:-win10}"        # winecfg windows version

# ---- Wine backend ----------------------------------------------------------
# gptk        : Apple Game Porting Toolkit (có D3DMetal, cần Xcode) - khuyến nghị
# wine-cx     : Gcenx wine-crossover (miễn phí, không D3DMetal, hợp game cũ)
WINE_BACKEND="${WINE_BACKEND:-wine-cx}"

# ---- Paths -----------------------------------------------------------------
ROOT_DIR="${ROOT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
RUNTIME_DIR="${RUNTIME_DIR:-$ROOT_DIR/runtime}"
# ---- Bộ chạy Wine --------------------------------------------------------------
# staging : Wine Staging (Gcenx), ổ C: ảo runtime/prefix. D3D9 qua OpenGL; KHÔNG có D3D11.
# cx      : Wine build từ mã nguồn CrossOver (scripts/build-wine-cx.sh) + DXMT (D3D10/11 sang
#           Metal), ổ C: ảo riêng runtime/prefix-cx. Chọn trong DBox (Start menu) hoặc
#           DBOX_BACKEND=cx. Lưu ở runtime/backend.
DBOX_BACKEND="${DBOX_BACKEND:-$(cat "$RUNTIME_DIR/backend" 2>/dev/null || echo staging)}"
CX_WINE="$(ls -d "$RUNTIME_DIR"/wine-cx-*/bin/wine 2>/dev/null | sort -V | tail -1)"
if [[ "$DBOX_BACKEND" == cx && -n "$CX_WINE" ]]; then
  WINEPREFIX="${WINEPREFIX:-$RUNTIME_DIR/prefix-cx}"
  WINE_BIN="${WINE_BIN:-$CX_WINE}"
else
  DBOX_BACKEND=staging
fi
WINEPREFIX="${WINEPREFIX:-$RUNTIME_DIR/prefix}"   # ổ C: ảo
DL_DIR="${DL_DIR:-$ROOT_DIR/dl}"                  # cache cài đặt (Garena, game...)
LOG_DIR="${LOG_DIR:-$ROOT_DIR/log}"
DIST_DIR="${DIST_DIR:-$ROOT_DIR/dist}"            # nơi xuất .app

export WINEPREFIX
# Mặc định: GIỮ log lỗi (err) để còn chẩn đoán; tắt fixme (rất nhiều, ít giá trị).
export WINEDEBUG="${WINEDEBUG:-err+all,fixme-all}"
# MoltenVK mặc định in ~150 dòng thông tin mỗi lần mở app; chỉ giữ lỗi.
export MVK_CONFIG_LOG_LEVEL="${MVK_CONFIG_LOG_LEVEL:-1}"

# ---- Helpers ---------------------------------------------------------------
log()  { printf '\033[1;36m[%s]\033[0m %s\n' "$APP_NAME" "$*"; }
warn() { printf '\033[1;33m[%s] CẢNH BÁO:\033[0m %s\n' "$APP_NAME" "$*" >&2; }
die()  { printf '\033[1;31m[%s] LỖI:\033[0m %s\n' "$APP_NAME" "$*" >&2; exit 1; }

# Tìm đường dẫn tới binary wine theo backend đã chọn.
# Ghi ra stdout; rỗng nếu chưa cài.
resolve_wine() {
  # 1) biến môi trường do người dùng chỉ định
  if [[ -n "${WINE_BIN:-}" && -x "${WINE_BIN:-}" ]]; then echo "$WINE_BIN"; return; fi
  # 2) các vị trí thường gặp
  local candidates=(
    "$RUNTIME_DIR/wine-staging/Wine Staging.app/Contents/Resources/wine/bin/wine64"
    "$RUNTIME_DIR/wine-staging/Wine Staging.app/Contents/Resources/wine/bin/wine"
    "/usr/local/opt/game-porting-toolkit/bin/wine64"
    "/opt/homebrew/opt/game-porting-toolkit/bin/wine64"
    "/Applications/Game Porting Toolkit.app/Contents/Resources/wine/bin/wine64"
    "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine64"
    "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine"
    "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine64"
    "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine"
    "/Applications/Wine Devel.app/Contents/Resources/wine/bin/wine64"
    "/Applications/Wine Devel.app/Contents/Resources/wine/bin/wine"
    "/usr/local/bin/wine64"
    "/usr/local/bin/wine"
    "/opt/homebrew/bin/wine64"
    "/opt/homebrew/bin/wine"
  )
  local c
  for c in "${candidates[@]}"; do
    [[ -x "$c" ]] && { echo "$c"; return; }
  done
  # 3) PATH
  command -v wine64 2>/dev/null && return
  command -v wine   2>/dev/null && return
  echo ""
}

mkdir -p "$RUNTIME_DIR" "$DL_DIR" "$LOG_DIR" "$DIST_DIR"
