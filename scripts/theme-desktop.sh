#!/usr/bin/env bash
# Trang trí desktop Windows ảo cho giống video: nền xanh, icon desktop quen thuộc.
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."
reg() { WINEDEBUG=-all "$WINE" reg "$@" >>"$LOG_DIR/theme.log" 2>&1 || true; }

log "Đặt nền xanh kiểu Windows..."
# Nền màu trơn (xanh dương) — khi Wallpaper rỗng, desktop dùng màu Background.
reg add 'HKCU\Control Panel\Colors' /v Background /d "0 99 177" /f
reg add 'HKCU\Control Panel\Desktop' /v Wallpaper /d "" /f
reg add 'HKCU\Control Panel\Desktop' /v WallpaperStyle /d "0" /f

# Hiện icon hệ thống trên desktop (My Computer, Recycle Bin...) nếu shell hỗ trợ.
reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel' \
  /v "{20D04FE0-3AEA-1069-A2D8-08002B30309D}" /t REG_DWORD /d 0 /f
reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel' \
  /v "{645FF040-5081-101B-9F08-00AA002F954E}" /t REG_DWORD /d 0 /f

log "Tạo icon desktop quen thuộc..."
DESKTOP="$WINEPREFIX/drive_c/users/$USER/Desktop"
mkdir -p "$DESKTOP"
# "My Computer" mở trình quản lý file; shortcut dạng .bat đáng tin cậy trên Wine.
printf '@echo off\r\nstart "" winefile\r\n'  > "$DESKTOP/My Computer.bat"
printf '@echo off\r\nstart "" control\r\n'   > "$DESKTOP/Control Panel.bat"

log "Xong. Mở lại desktop để thấy nền xanh + icon."
