#!/usr/bin/env bash
# Add apps to DBox:
#   provision-apps.sh builtins      -> create shortcuts for Wine built-in apps (no network needed)
#   provision-apps.sh firefox       -> download + install one app by key from apps/catalog.tsv
#   provision-apps.sh all           -> builtins + every app in the catalog
#   provision-apps.sh               -> default = builtins + firefox
. "$(dirname "$0")/config.sh"

WINE="$(resolve_wine)"
[[ -n "$WINE" ]] || die "Chưa có Wine. Chạy setup-wine.sh và create-prefix.sh trước."
[[ -f "$WINEPREFIX/system.reg" ]] || die "Chưa có prefix. Chạy create-prefix.sh trước."

CATALOG="$ROOT_DIR/apps/catalog.tsv"
BUNDLED="$ROOT_DIR/apps/installers"   # installers bundled with DBox.app (packaging/apps.lock)
DESKTOP="$WINEPREFIX/drive_c/users/$USER/Desktop"
mkdir -p "$DESKTOP"

# --- Wine built-in apps ---------------------------------------------------
# Built-in icons are drawn by DBox itself from the BUILTINS constant (ui/src-tauri/src/main.rs); no file is needed on
# the Desktop. This script used to create .bat files here; now it only removes old .bat files that it created itself
# (same name + same content) and leaves the user's other files alone.
remove_legacy_builtin() { # display_name  windows_command
  local f="$DESKTOP/$1.bat"
  [[ -f "$f" ]] || return 0
  if [[ "$(cat "$f")" == "$(printf '@echo off\r\nstart "" %s\r' "$2")" ]]; then
    rm -f "$f"
    log "  - dọn $1.bat cũ"
  fi
}

provision_builtins() {
  log "App built-in có sẵn trong DBox (không tạo file trên Desktop)."
  remove_legacy_builtin "Notepad"        "notepad"
  remove_legacy_builtin "WordPad"        "wordpad"
  remove_legacy_builtin "File Manager"   "winefile"
  remove_legacy_builtin "Control Panel"  "control"
  remove_legacy_builtin "Command Prompt" "cmd"
  remove_legacy_builtin "Task Manager"   "taskmgr"
  remove_legacy_builtin "Registry"       "regedit"
}

# --- Download + install apps from the catalog ------------------------------
install_from_catalog() { # key
  local want="$1" key name url args note line
  [[ -f "$CATALOG" ]] || die "Không thấy catalog: $CATALOG"
  local found=0
  while IFS=$'\t' read -r key name url args note; do
    [[ -z "${key:-}" || "${key:0:1}" == "#" ]] && continue
    [[ "$key" != "$want" ]] && continue
    found=1
    [[ -n "$url" ]] || die "App '$key' chưa có URL trong catalog."
    local out
    case "$url" in
      *.zip) out="$DL_DIR/$key.zip" ;;
      *)     out="$DL_DIR/$key.exe" ;;
    esac
    if [[ -s "$BUNDLED/$key.exe" ]]; then
      out="$BUNDLED/$key.exe"
      log "Cài $name từ bộ cài đi kèm DBox"
    elif [[ -s "$out" ]]; then
      log "Tải $name ... (đã có $out, bỏ qua tải)"
    else
      log "Tải $name ..."
      curl -fL --retry 3 -o "$out" "$url" || { warn "Tải $name lỗi (URL có thể đã đổi version trong catalog)."; return 1; }
    fi
    if [[ "$out" == *.zip ]]; then
      log "  Giải nén $name vào ổ C:\\$key"
      mkdir -p "$WINEPREFIX/drive_c/$key"
      /usr/bin/unzip -oq "$out" -d "$WINEPREFIX/drive_c/$key" || warn "Giải nén lỗi."
    else
      # Copy into the virtual C: drive and run via a C:\ path: the Z: drive is removed so Wine cannot translate
      # Mac paths, and the CrossOver build crashes (code 139) on such paths.
      local inbox="$WINEPREFIX/drive_c/users/$USER/Downloads/DBox"
      mkdir -p "$inbox"
      cp -c "$out" "$inbox/$key.exe" 2>/dev/null || cp "$out" "$inbox/$key.exe"
      log "  Cài $name (thầm: ${args:-<không>})"
      # shellcheck disable=SC2086
      "$WINE" "C:\\users\\$USER\\Downloads\\DBox\\$key.exe" ${args:-} >>"$LOG_DIR/install-$key.log" 2>&1 || \
        warn "$name cài có thể chưa trọn; xem log/install-$key.log"
    fi
    log "  Xong $name."
  done < "$CATALOG"
  [[ "$found" -eq 1 ]] || die "Không thấy key '$want' trong catalog. Xem apps/catalog.tsv."
}

# --- Dispatch ---------------------------------------------------------------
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
