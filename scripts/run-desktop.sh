#!/usr/bin/env bash
# Open a Windows app as its OWN MAC WINDOW (rootless mode).
# (Wine's virtual desktop cannot draw a background on recent macOS, so DBox uses rootless.)
# Usage: run-desktop.sh                       -> open File Manager (My Computer)
#       run-desktop.sh notepad               -> open a built-in app
#       run-desktop.sh "/path/to/app.exe" .. -> run an .exe
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy setup-wine.sh và create-prefix.sh trước."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."

target="${1:-winefile}"   # default: File Manager (My Computer)
ts="$(date +%Y%m%d-%H%M%S)"
logf="$LOG_DIR/run-$ts.log"
shift || true

# Wine's virtual desktop must be OFF: if on, Wine cannot draw a background on macOS but still draws its own
# taskbar (the "Start" button) floating at the bottom edge of the screen, outside the DBox frame. This setting
# can be rewritten when `explorer /desktop=...` runs, so check every time (a file read: fast).
if grep -A3 '^\[Software\\\\Wine\\\\Explorer\]' "$WINEPREFIX/user.reg" 2>/dev/null | grep -q '^"Desktop"='; then
  warn "Gỡ thiết lập desktop ảo của Wine (gây taskbar Wine lơ lửng ngoài DBox)."
  WINEDEBUG=-all "$WINE" reg delete 'HKCU\Software\Wine\Explorer' /v Desktop /f >/dev/null 2>&1 || true
fi

# Rootless: run directly, one Mac window per app. Do NOT use explorer /desktop.
if [[ "${DBOX_CAPTURE:-}" == 1 ]]; then
  # DBox reads the output itself (logging, error detection, exit code tracking): merge stderr into stdout.
  exec "$WINE" "$target" "$@" 2>&1
fi
log "Mở '$target' (rootless)... log: $logf"
exec "$WINE" "$target" "$@" >>"$logf" 2>&1
