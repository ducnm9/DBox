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
  # Runtime thiếu Wine Mono (.NET) hoặc Wine Gecko (trình duyệt nhúng): Wine sẽ mở hộp thoại
  # "install_mono" / "install_gecko" rồi wineboot đứng chờ mãi (rootless nên không thấy hộp).
  # Chỉ khi khởi tạo, tắt hai DLL đó (mscoree, mshtml = rỗng) để Wine không hỏi. Các app cần
  # .NET hoặc IE nhúng thì cài add-on sau. Runtime đã kèm đủ add-on thì giữ nguyên như cũ.
  INIT_OVERRIDES="${WINEDLLOVERRIDES:-}"
  ADDONS="$(dirname "$WINE_DIR")/share/wine"
  if [[ ! -d "$ADDONS/mono" || -z "$(ls -A "$ADDONS/mono" 2>/dev/null)" || \
        ! -d "$ADDONS/gecko" || -z "$(ls -A "$ADDONS/gecko" 2>/dev/null)" ]]; then
    log "Runtime không kèm Mono/Gecko: khởi tạo không hỏi tải add-on."
    INIT_OVERRIDES="${INIT_OVERRIDES:+$INIT_OVERRIDES;}mscoree,mshtml="
  fi
  # Khởi tạo prefix. WINEARCH=win64 để chạy cả app 32/64-bit.
  WINEDLLOVERRIDES="$INIT_OVERRIDES" WINEARCH=win64 "$WINE" wineboot --init 2>>"$LOG_DIR/prefix.log" || \
    WINEDLLOVERRIDES="$INIT_OVERRIDES" "$WINEBOOT" --init 2>>"$LOG_DIR/prefix.log" || true
  # Chờ wineserver xong.
  "$WINE_DIR/wineserver" -w 2>/dev/null || true
fi

# Đặt phiên bản Windows qua registry (không cần mở winecfg GUI).
set_win_version() {
  local v="$1"  # win10 / win7
  WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine' /v Version /d "$v" /f \
    2>>"$LOG_DIR/prefix.log" || true
}
set_win_version "$WIN_VERSION"

# Wine tạo sẵn "z: -> /" (cả ổ cứng Mac) khi tạo ổ C: ảo mới: mọi chương trình Windows, hộp
# thoại mở file và My Computer đều thấy mọi file của người dùng. Gỡ đi. Wine chỉ tạo ổ này một
# lần (lúc tạo thư mục dosdevices) nên gỡ là hết. File cần dùng thì thả vào DBox (DBox chép vào ổ C:).
if [[ -L "$WINEPREFIX/dosdevices/z:" && "$(readlink "$WINEPREFIX/dosdevices/z:")" == "/" ]]; then
  rm "$WINEPREFIX/dosdevices/z:" && log "Đã gỡ ổ Z: (trỏ tới cả ổ cứng Mac)."
fi

# Bộ chạy CrossOver: cài DXMT (Direct3D 10/11 sang Metal) cho ổ C: ảo mới.
if [[ "$DBOX_BACKEND" == cx ]]; then
  bash "$(dirname "$0")/install-dxmt.sh" "$(dirname "$(dirname "$WINE")")" "$WINEPREFIX" || warn "Cài DXMT lỗi"
fi

# Khi app crash, Wine gọi winedbg; mặc định winedbg mở hộp thoại và CHỜ người dùng bấm.
# Ở chế độ rootless hộp thoại đó không hiện ra đâu cả, nên app crash trông như bị treo mãi.
# Tắt hộp thoại: winedbg ghi lỗi rồi kết thúc, app thoát và DBox báo được là đã crash.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\WineDbg' /v ShowCrashDialog /t REG_DWORD /d 0 /f \
  2>>"$LOG_DIR/prefix.log" >/dev/null || true
# Không cho app đổi độ phân giải thật của Mac: app (game toàn màn hình) chỉ "tưởng" đã đổi.
WINEDEBUG=-all "$WINE" reg add 'HKCU\Software\Wine\X11 Driver' /v EmulateModeset /d y /f \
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
