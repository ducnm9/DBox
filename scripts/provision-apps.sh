#!/usr/bin/env bash
# Cho app vào DBox:
#   provision-apps.sh builtins      -> tạo shortcut app built-in của Wine (không cần mạng)
#   provision-apps.sh firefox       -> tải + cài 1 app theo key trong apps/catalog.tsv
#   provision-apps.sh all           -> builtins + tất cả app trong catalog
#   provision-apps.sh               -> mặc định = builtins + firefox
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy setup-wine.sh và create-prefix.sh trước."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."

CATALOG="$ROOT_DIR/apps/catalog.tsv"
DESKTOP="$WINEPREFIX/drive_c/users/$USER/Desktop"
mkdir -p "$DESKTOP"

# --- Shortcut cho app built-in của Wine --------------------------------------
# Tạo file .bat trên desktop Windows; double-click là chạy.
make_builtin() { # tên_hiển_thị  lệnh_windows
  local name="$1" cmd="$2"
  printf '@echo off\r\nstart "" %s\r\n' "$cmd" > "$DESKTOP/$name.bat"
  log "  + $name"
}

provision_builtins() {
  log "Tạo shortcut app built-in..."
  make_builtin "Notepad"        "notepad"
  make_builtin "WordPad"        "wordpad"
  make_builtin "File Manager"   "winefile"
  make_builtin "Control Panel"  "control"
  make_builtin "Command Prompt" "cmd"
  make_builtin "Task Manager"   "taskmgr"
  make_builtin "Registry"       "regedit"
}

# --- Tải + cài app từ catalog ------------------------------------------------
install_from_catalog() { # key
  local want="$1" key name url args note line
  [[ -f "$CATALOG" ]] || die "Không thấy catalog: $CATALOG"
  local found=0
  while IFS=$'\t' read -r key name url args note; do
    [[ -z "${key:-}" || "${key:0:1}" == "#" ]] && continue
    [[ "$key" != "$want" ]] && continue
    found=1
    [[ -n "$url" ]] || die "App '$key' chưa có URL trong catalog."
    local out="$DL_DIR/$key${url##*.}"
    case "$url" in
      *.zip) out="$DL_DIR/$key.zip" ;;
      *)     out="$DL_DIR/$key.exe" ;;
    esac
    log "Tải $name ..."
    if [[ -s "$out" ]]; then
      log "  (đã có $out, bỏ qua tải)"
    else
      curl -fL --retry 3 -o "$out" "$url" || { warn "Tải $name lỗi (URL có thể đã đổi version trong catalog)."; return 1; }
    fi
    if [[ "$out" == *.zip ]]; then
      log "  Giải nén $name vào ổ C:\\$key"
      mkdir -p "$WINEPREFIX/drive_c/$key"
      /usr/bin/unzip -oq "$out" -d "$WINEPREFIX/drive_c/$key" || warn "Giải nén lỗi."
    else
      log "  Cài $name (thầm: ${args:-<không>})"
      # shellcheck disable=SC2086
      "$WINE" "$out" ${args:-} >>"$LOG_DIR/install-$key.log" 2>&1 || \
        warn "$name cài có thể chưa trọn; xem log/install-$key.log"
    fi
    log "  Xong $name."
  done < "$CATALOG"
  [[ "$found" -eq 1 ]] || die "Không thấy key '$want' trong catalog. Xem apps/catalog.tsv."
}

# --- Điều phối ---------------------------------------------------------------
case "${1:-default}" in
  builtins) provision_builtins ;;
  all)
    provision_builtins
    while IFS=$'\t' read -r key _; do
      [[ -z "${key:-}" || "${key:0:1}" == "#" ]] && continue
      install_from_catalog "$key" || true
    done < "$CATALOG"
    ;;
  default)
    provision_builtins
    install_from_catalog firefox || true
    ;;
  *)
    install_from_catalog "$1"
    ;;
esac

log "Hoàn tất. Mở desktop xem: scripts/run-desktop.sh"
