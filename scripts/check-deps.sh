#!/usr/bin/env bash
# Check that the machine meets the requirements.
. "$(dirname "$0")/config.sh"

ok=1
check() { # description  condition(0=pass)
  if [[ "$2" -eq 0 ]]; then printf '  \033[1;32m✓\033[0m %s\n' "$1";
  else printf '  \033[1;31m✗\033[0m %s\n' "$1"; ok=0; fi
}

log "Kiểm tra môi trường..."

# Chip
[[ "$(uname -m)" == "arm64" ]]; check "Apple Silicon (arm64)" $?

# Rosetta (Wine's win32 runs through Rosetta)
if /usr/bin/pgrep -q oahd || arch -x86_64 /usr/bin/true 2>/dev/null; then r=0; else r=1; fi
check "Rosetta 2 (chạy: softwareupdate --install-rosetta)" $r

# Homebrew (only needed to build Wine from source: scripts/build-wine-cx.sh)
command -v brew >/dev/null 2>&1; check "Homebrew (để build Wine)" $?

# Wine
w="$(resolve_wine)"
[[ -n "$w" ]]; check "Wine, bộ chạy $DBOX_BACKEND${w:+ -> $w}" $?

# Free disk space (Garena/FC Online needs a lot, ~45GB; old games need little)
free_gb=$(df -g "$HOME" | awk 'NR==2{print $4}')
[[ "${free_gb:-0}" -ge 10 ]]; check "Dung lượng trống ≥10GB (hiện ${free_gb:-?}GB)" $?

echo
if [[ "$ok" -eq 1 ]]; then
  log "Đủ điều kiện. Bước tiếp: scripts/setup-wine.sh (nếu chưa có Wine), rồi create-prefix.sh"
else
  warn "Còn thiếu vài thứ ở trên. Xử lý xong rồi chạy lại."
  exit 1
fi
