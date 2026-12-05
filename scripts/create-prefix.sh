#!/usr/bin/env bash
# Create the virtual C: drive (wineprefix) and basic configuration: Windows version, desktop mode.
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy scripts/setup-wine.sh trước."
WINE_DIR="$(dirname "$WINE")"
WINEBOOT="$WINE_DIR/wineboot"
WINECFG="$WINE_DIR/winecfg"

log "Tạo wineprefix tại: $WINEPREFIX (Windows=$WIN_VERSION)"

if [[ -f "$WINEPREFIX/system.reg" ]]; then
  log "Prefix đã tồn tại, bỏ qua khởi tạo. (Xoá thư mục runtime/prefix nếu muốn làm lại)"
else
  # Runtime lacks Wine Mono (.NET) or Wine Gecko (embedded browser): Wine opens an "install_mono" / "install_gecko"
  # dialog and wineboot waits forever (rootless, so the dialog is invisible).
  # Only at init time, disable those two DLLs (mscoree, mshtml = empty) so Wine does not ask. Apps that need
  # .NET or embedded IE install the add-ons later. If the runtime already bundles the add-ons, leave them as is.
  INIT_OVERRIDES="${WINEDLLOVERRIDES:-}"
  ADDONS="$(dirname "$WINE_DIR")/share/wine"
  if [[ ! -d "$ADDONS/mono" || -z "$(ls -A "$ADDONS/mono" 2>/dev/null)" || \
        ! -d "$ADDONS/gecko" || -z "$(ls -A "$ADDONS/gecko" 2>/dev/null)" ]]; then
    log "Runtime không kèm Mono/Gecko: khởi tạo không hỏi tải add-on."
    INIT_OVERRIDES="${INIT_OVERRIDES:+$INIT_OVERRIDES;}mscoree,mshtml="
  fi
  # Initialize the prefix. WINEARCH=win64 to run both 32- and 64-bit apps.
  WINEDLLOVERRIDES="$INIT_OVERRIDES" WINEARCH=win64 "$WINE" wineboot --init 2>>"$LOG_DIR/prefix.log" || \
    WINEDLLOVERRIDES="$INIT_OVERRIDES" "$WINEBOOT" --init 2>>"$LOG_DIR/prefix.log" || true
  # Wait for wineserver to finish.
  "$WINE_DIR/wineserver" -w 2>/dev/null || true
fi

# Set the Windows version via the registry (no need to open the winecfg GUI).
set_win_version() {
  local v="$1"  # win10 / win7
  WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine' /v Version /d "$v" /f \
    2>>"$LOG_DIR/prefix.log" || true
}
set_win_version "$WIN_VERSION"

# Wine creates "z: -> /" (the whole Mac disk) when it makes a new virtual C: drive: every Windows program, file-open
# dialog and My Computer would see all of the user's files. Remove it. Wine only creates this drive once
# (when creating the dosdevices directory), so removing it is permanent. Files that are needed go into DBox (DBox copies them to C:).
if [[ -L "$WINEPREFIX/dosdevices/z:" && "$(readlink "$WINEPREFIX/dosdevices/z:")" == "/" ]]; then
  rm "$WINEPREFIX/dosdevices/z:" && log "Đã gỡ ổ Z: (trỏ tới cả ổ cứng Mac)."
fi

# CrossOver backend: install DXMT (Direct3D 10/11 to Metal) for the new virtual C: drive.
if [[ "$DBOX_BACKEND" == cx ]]; then
  bash "$(dirname "$0")/install-dxmt.sh" "$(dirname "$(dirname "$WINE")")" "$WINEPREFIX" || warn "Cài DXMT lỗi"
fi

# When an app crashes, Wine calls winedbg; by default winedbg opens a dialog and WAITS for the user to click.
# In rootless mode that dialog never appears, so a crashed app looks hung forever.
# Turn the dialog off: winedbg logs the error and exits, the app quits and DBox can report the crash.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\WineDbg' /v ShowCrashDialog /t REG_DWORD /d 0 /f \
  2>>"$LOG_DIR/prefix.log" >/dev/null || true
# Do not let apps change the real Mac resolution: the app (a fullscreen game) only "thinks" it changed.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\X11 Driver' /v EmulateModeset /d y /f \
  2>>"$LOG_DIR/prefix.log" >/dev/null || true

# ROOTLESS MODE: do NOT enable virtual desktop (Wine's virtual desktop cannot draw a background
# on recent macOS). Each Windows app opens as its own Mac window.
# If an old desktop configuration exists, remove it.
WINEDEBUG=-all "$WINE" reg delete 'HKCU\Software\Wine\Explorer' /v Desktop /f \
  2>/dev/null || true

# Detach Wine's user folders from the real macOS folders (privacy +
# self-contained). By default Wine symlinks Desktop/My Documents... into your ~/.
isolate_userdir() { # folder name under users/$USER
  local d="$WINEPREFIX/drive_c/users/$USER/$1"
  if [[ -L "$d" ]]; then rm "$d"; mkdir -p "$d"; fi
}
for sub in Desktop Documents Downloads Music Pictures Videos; do
  isolate_userdir "$sub"
done

log "Prefix sẵn sàng (rootless — mỗi app một cửa sổ)."
log "  Ổ C:  -> $WINEPREFIX/drive_c"
log "Bước tiếp: scripts/run-desktop.sh (mở File Manager), hoặc chạy app DBox."
