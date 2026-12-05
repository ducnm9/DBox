#!/usr/bin/env bash
# Shared configuration for all DBox scripts. Usage: . "$(dirname "$0")/config.sh"
#
# Run from the repo (dev): everything lives in the repo (runtime/, dl/, log/).
# Run from DBox.app (release): DBox presets RUNTIME_DIR, LOG_DIR, DL_DIR, DBOX_CX_WINE pointing into
# ~/Library/Application Support/DBox and the Wine build bundled with the app (ui/src-tauri/src/paths.rs).

set -euo pipefail

APP_NAME="${APP_NAME:-DBox}"
WIN_VERSION="${WIN_VERSION:-win10}"        # Windows version that Wine reports to apps

# ---- Directories -----------------------------------------------------------
ROOT_DIR="${ROOT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"   # contains scripts/, apps/
RUNTIME_DIR="${RUNTIME_DIR:-$ROOT_DIR/runtime}"   # virtual C: drive, "backend" file, (dev) built Wine
DL_DIR="${DL_DIR:-$ROOT_DIR/dl}"                  # downloaded files (DXMT, app installers, Wine source)
LOG_DIR="${LOG_DIR:-$ROOT_DIR/log}"
DIST_DIR="${DIST_DIR:-$ROOT_DIR/dist}"            # release package (packaging/)

# ---- Wine backend -------------------------------------------------------------
# cx      : Wine built from CrossOver source (scripts/build-wine-cx.sh) + DXMT (D3D10/11 to
#           Metal), virtual C: drive $RUNTIME_DIR/prefix-cx. The release bundles only this backend.
# staging : Wine Staging (Gcenx, scripts/setup-wine.sh), virtual C: drive $RUNTIME_DIR/prefix. D3D9 only.
# The choice is stored in $RUNTIME_DIR/backend (DBox: Start menu); DBOX_BACKEND overrides it. If the chosen backend
# is missing, use the other one; if none is chosen, prefer cx. Same rules as main.rs (backend()).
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
# Default: KEEP error logs (err) for diagnosis; turn off fixme (very noisy, low value).
export WINEDEBUG="${WINEDEBUG:-err+all,fixme-all}"
# MoltenVK prints ~150 lines of info on every app launch by default; keep only errors.
export MVK_CONFIG_LOG_LEVEL="${MVK_CONFIG_LOG_LEVEL:-1}"

# ---- Helpers ---------------------------------------------------------------
log()  { printf '\033[1;36m[%s]\033[0m %s\n' "$APP_NAME" "$*"; }
warn() { printf '\033[1;33m[%s] CẢNH BÁO:\033[0m %s\n' "$APP_NAME" "$*" >&2; }
die()  { printf '\033[1;31m[%s] LỖI:\033[0m %s\n' "$APP_NAME" "$*" >&2; exit 1; }

# Wine binary of the selected backend (stdout); empty if none.
resolve_wine() {
  if [[ -n "${WINE_BIN:-}" && -x "${WINE_BIN:-}" ]]; then echo "$WINE_BIN"; return; fi
  echo ""
}

mkdir -p "$RUNTIME_DIR" "$DL_DIR" "$LOG_DIR"
