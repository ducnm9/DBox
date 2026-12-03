#!/usr/bin/env bash
# Cài đặt Wine runtime theo WINE_BACKEND.
# Đây là bước tải nặng; chạy một lần.
. "$(dirname "$0")/config.sh"

existing="$(resolve_wine)"
if [[ -n "$existing" ]]; then
  log "Đã có Wine: $existing"
  log "Muốn cài lại thì gỡ trước, rồi chạy lại script này."
  exit 0
fi

command -v brew >/dev/null 2>&1 || die "Chưa có Homebrew. Cài tại https://brew.sh"

case "$WINE_BACKEND" in
  gptk)
    log "Cài Apple Game Porting Toolkit (có D3DMetal)..."
    log "Lưu ý: bước này tải khá nặng, có thể mất vài phút."
    # Tap cộng đồng Gcenx cung cấp cask GPTK dựng sẵn cho Apple Silicon.
    brew tap gcenx/wine || true
    # Homebrew mới yêu cầu tin tưởng tap bên thứ ba trước khi cài cask.
    brew trust gcenx/wine 2>/dev/null || true
    # Cask tự strip quarantine + codesign ở postflight (không cần --no-quarantine).
    brew install --cask game-porting-toolkit \
      || die "Cài GPTK thất bại. Xem lại log brew ở trên. Có thể thử WINE_BACKEND=wine-cx."
    ;;
  wine-cx)
    log "Cài Gcenx wine@staging (Wine 11, hợp macOS mới + game đời mới)..."
    brew tap gcenx/wine || true
    brew trust gcenx/wine 2>/dev/null || true
    # wine@staging xung đột với GPTK/wine-stable — gỡ nếu đang có.
    brew uninstall --cask game-porting-toolkit 2>/dev/null || true
    brew uninstall --cask wine-stable 2>/dev/null || true
    brew install --cask wine@staging \
      || die "Cài wine@staging thất bại. Xem log brew ở trên."
    ;;
  *)
    die "WINE_BACKEND không hợp lệ: $WINE_BACKEND (chọn gptk hoặc wine-cx)"
    ;;
esac

w="$(resolve_wine)"
[[ -n "$w" ]] || die "Cài xong nhưng không tìm thấy binary wine. Kiểm tra lại."
log "Xong. Wine: $w"
log "Bước tiếp: scripts/create-prefix.sh"
