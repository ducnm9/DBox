#!/usr/bin/env bash
# Tạo ổ C: ảo (wineprefix) và cấu hình cơ bản: Windows version, desktop mode.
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
  # Khởi tạo prefix. WINEARCH=win64 để chạy cả app 32/64-bit.
  WINEARCH=win64 "$WINE" wineboot --init 2>>"$LOG_DIR/prefix.log" || \
    "$WINEBOOT" --init 2>>"$LOG_DIR/prefix.log" || true
  # Chờ wineserver xong.
  "$WINE_DIR/wineserver" -w 2>/dev/null || true
fi

# Đặt phiên bản Windows qua registry (không cần mở winecfg GUI).
set_win_version() {
  local v="$1"  # win10 / win7
  cat > "$RUNTIME_DIR/_winver.reg" <<EOF
Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\\Software\\Wine]
EOF
  WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine' /v Version /d "$v" /f \
    2>>"$LOG_DIR/prefix.log" || true
}
set_win_version "$WIN_VERSION"

# Bật virtual desktop (chế độ "desktop Windows trong cửa sổ") qua registry.
# Tương đương winecfg > Graphics > Emulate a virtual desktop.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\Explorer' /v Desktop /d Default /f \
  2>>"$LOG_DIR/prefix.log" || true
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\Explorer\Desktops' /v Default /d "$WIN_DESKTOP_RES" /f \
  2>>"$LOG_DIR/prefix.log" || true

# Trang trí desktop cho giống Windows (nền xanh + icon).
bash "$(dirname "$0")/theme-desktop.sh" || warn "Bỏ qua trang trí desktop."

log "Prefix sẵn sàng."
log "  Ổ C:  -> $WINEPREFIX/drive_c"
log "  Desktop Windows -> $WINEPREFIX/drive_c/users/$USER/Desktop"
log "Bước tiếp: scripts/run-desktop.sh để mở desktop Windows ảo."
