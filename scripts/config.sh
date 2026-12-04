#!/usr/bin/env bash
# Cấu hình dùng chung cho mọi script của DBox. Dùng: . "$(dirname "$0")/config.sh"
#
# Chạy từ repo (dev): mọi thứ nằm trong repo (runtime/, dl/, log/).
# Chạy từ DBox.app (release): DBox đặt sẵn RUNTIME_DIR, LOG_DIR, DL_DIR, DBOX_CX_WINE trỏ vào
# ~/Library/Application Support/DBox và bản Wine đi kèm app (ui/src-tauri/src/paths.rs).

set -euo pipefail

APP_NAME="${APP_NAME:-DBox}"
WIN_VERSION="${WIN_VERSION:-win10}"        # phiên bản Windows mà Wine báo cho app

# ---- Thư mục -----------------------------------------------------------------
ROOT_DIR="${ROOT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"   # chứa scripts/, apps/
RUNTIME_DIR="${RUNTIME_DIR:-$ROOT_DIR/runtime}"   # ổ C: ảo, file "backend", (dev) Wine đã build
DL_DIR="${DL_DIR:-$ROOT_DIR/dl}"                  # file tải về (DXMT, bộ cài app, mã nguồn Wine)
LOG_DIR="${LOG_DIR:-$ROOT_DIR/log}"
DIST_DIR="${DIST_DIR:-$ROOT_DIR/dist}"            # gói phát hành (packaging/)

# ---- Bộ chạy Wine --------------------------------------------------------------
# cx      : Wine build từ mã nguồn CrossOver (scripts/build-wine-cx.sh) + DXMT (D3D10/11 sang
#           Metal), ổ C: ảo $RUNTIME_DIR/prefix-cx. Bản release chỉ kèm bộ này.
# staging : Wine Staging (Gcenx, scripts/setup-wine.sh), ổ C: ảo $RUNTIME_DIR/prefix. Chỉ D3D9.
# Lựa chọn lưu ở $RUNTIME_DIR/backend (DBox: Start menu), DBOX_BACKEND ghi đè. Bộ đã chọn mà
# không có thì dùng bộ còn lại; chưa chọn thì ưu tiên cx. Cùng quy tắc với main.rs (backend()).
STAGING_WINE_DIR="$RUNTIME_DIR/wine-staging/Wine Staging.app/Contents/Resources/wine/bin"
CX_WINE="${DBOX_CX_WINE:-$(ls -d "$RUNTIME_DIR"/wine-cx-*/bin/wine 2>/dev/null | sort -V | tail -1 || true)}"
STAGING_WINE=""
for c in "$STAGING_WINE_DIR/wine64" "$STAGING_WINE_DIR/wine" \
         "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine"; do
  [[ -x "$c" ]] && { STAGING_WINE="$c"; break; }
done
DBOX_BACKEND="${DBOX_BACKEND:-$(cat "$RUNTIME_DIR/backend" 2>/dev/null || true)}"
if [[ "$DBOX_BACKEND" == staging && ( -n "$STAGING_WINE" || -z "$CX_WINE" ) ]]; then
  DBOX_BACKEND=staging
elif [[ -n "$CX_WINE" ]]; then
  DBOX_BACKEND=cx
else
  DBOX_BACKEND=staging
fi
if [[ "$DBOX_BACKEND" == cx ]]; then
  WINEPREFIX="${WINEPREFIX:-$RUNTIME_DIR/prefix-cx}"
  WINE_BIN="${WINE_BIN:-$CX_WINE}"
else
  WINEPREFIX="${WINEPREFIX:-$RUNTIME_DIR/prefix}"
  WINE_BIN="${WINE_BIN:-$STAGING_WINE}"
fi

export WINEPREFIX DBOX_BACKEND
# Mặc định: GIỮ log lỗi (err) để còn chẩn đoán; tắt fixme (rất nhiều, ít giá trị).
export WINEDEBUG="${WINEDEBUG:-err+all,fixme-all}"
# MoltenVK mặc định in ~150 dòng thông tin mỗi lần mở app; chỉ giữ lỗi.
export MVK_CONFIG_LOG_LEVEL="${MVK_CONFIG_LOG_LEVEL:-1}"

# ---- Helpers ---------------------------------------------------------------
log()  { printf '\033[1;36m[%s]\033[0m %s\n' "$APP_NAME" "$*"; }
warn() { printf '\033[1;33m[%s] CẢNH BÁO:\033[0m %s\n' "$APP_NAME" "$*" >&2; }
die()  { printf '\033[1;31m[%s] LỖI:\033[0m %s\n' "$APP_NAME" "$*" >&2; exit 1; }

# Binary wine của bộ chạy đang chọn (stdout); rỗng nếu chưa có.
resolve_wine() {
  if [[ -n "${WINE_BIN:-}" && -x "${WINE_BIN:-}" ]]; then echo "$WINE_BIN"; return; fi
  echo ""
}

mkdir -p "$RUNTIME_DIR" "$DL_DIR" "$LOG_DIR"
