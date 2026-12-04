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

# Khi app crash, Wine gọi winedbg; mặc định winedbg mở hộp thoại và CHỜ người dùng bấm.
# Ở chế độ rootless hộp thoại đó không hiện ra đâu cả, nên app crash trông như bị treo mãi.
# Tắt hộp thoại: winedbg ghi lỗi rồi kết thúc, app thoát và DBox báo được là đã crash.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\WineDbg' /v ShowCrashDialog /t REG_DWORD /d 0 /f \
  2>>"$LOG_DIR/prefix.log" >/dev/null || true

# CHẾ ĐỘ ROOTLESS: KHÔNG bật virtual desktop (desktop ảo Wine không vẽ được nền
# trên macOS mới). Mỗi app Windows mở thành một cửa sổ Mac riêng.
# Nếu lỡ có cấu hình desktop cũ thì gỡ đi.
WINEDEBUG=-all "$WINE" reg delete 'HKCU\Software\Wine\Explorer' /v Desktop /f \
  2>/dev/null || true

# Tách các thư mục người dùng của Wine khỏi thư mục thật của macOS (riêng tư +
# tự chứa). Mặc định Wine symlink Desktop/My Documents... vào ~/ của bạn.
isolate_userdir() { # tên thư mục trong users/$USER
  local d="$WINEPREFIX/drive_c/users/$USER/$1"
  if [[ -L "$d" ]]; then rm "$d"; mkdir -p "$d"; fi
}
for sub in Desktop Documents Downloads Music Pictures Videos; do
  isolate_userdir "$sub"
done

log "Prefix sẵn sàng (rootless — mỗi app một cửa sổ)."
log "  Ổ C:  -> $WINEPREFIX/drive_c"
log "Bước tiếp: scripts/run-desktop.sh (mở File Manager), hoặc chạy app DBox."
