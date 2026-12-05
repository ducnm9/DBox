#!/usr/bin/env bash
# Install DXMT (Direct3D 10/11 to Metal, github.com/3Shain/dxmt) into a Wine build made from the CrossOver
# source (scripts/build-wine-cx.sh). Plain Wine Staging CANNOT use DXMT.
#
# Usage: scripts/install-dxmt.sh <Wine dir> <virtual C: drive> [DXMT version]
#       scripts/install-dxmt.sh --remove <Wine dir> <virtual C: drive>     (restores Wine's d3d11)
# Default is DXMT v0.80: the last MIT-licensed release (later releases switched to LGPL).
# Wine's original DLLs are kept as <name>.dll.wined3d so they can be restored.
# With no virtual C: drive (e.g. when building the release runtime): pass "-" as <virtual C: drive>.
. "$(dirname "$0")/config.sh"

remove=0
[[ "${1:-}" == "--remove" ]] && { remove=1; shift; }
WINE_DIR="${1:?thiếu thư mục Wine (vd runtime/wine-cx-26.2.0)}"
PFX="${2:?thiếu ổ C: ảo (vd runtime/prefix-cx)}"
VER="${3:-v0.80}"
LIB="$WINE_DIR/lib/wine"
[[ -d "$LIB/x86_64-windows" ]] || die "Không thấy $LIB/x86_64-windows"
DLLS=(d3d11 dxgi d3d10core)

if (( remove )); then
  for a in x86_64-windows i386-windows; do
    for d in "${DLLS[@]}"; do
      [[ -f "$LIB/$a/$d.dll.wined3d" ]] && mv -f "$LIB/$a/$d.dll.wined3d" "$LIB/$a/$d.dll"
    done
    rm -f "$LIB/$a/winemetal.dll"
  done
  rm -f "$LIB/x86_64-unix/winemetal.so" "$PFX/drive_c/windows/system32/winemetal.dll" "$PFX/drive_c/windows/syswow64/winemetal.dll"
  log "Đã gỡ DXMT khỏi $WINE_DIR"
  exit 0
fi

SRC="$DL_DIR/dxmt/$VER"
# Wine already has DXMT (release build: installed at runtime build time, inside the read-only DBox.app): only copy
# winemetal.dll into the virtual C: drive and leave the Wine directory untouched.
if [[ -f "$LIB/x86_64-unix/winemetal.so" && -f "$LIB/x86_64-windows/d3d11.dll.wined3d" ]]; then
  if [[ "$PFX" != "-" ]]; then
    mkdir -p "$PFX/drive_c/windows/system32" "$PFX/drive_c/windows/syswow64"
    cp -f "$LIB/x86_64-windows/winemetal.dll" "$PFX/drive_c/windows/system32/winemetal.dll"
    cp -f "$LIB/i386-windows/winemetal.dll" "$PFX/drive_c/windows/syswow64/winemetal.dll"
  fi
  log "DXMT đã có trong $WINE_DIR (ổ C: ảo $PFX)"
  exit 0
fi
if [[ ! -d "$SRC" ]]; then
  log "Tải DXMT $VER"
  mkdir -p "$DL_DIR/dxmt"
  tgz="$DL_DIR/dxmt-$VER-builtin.tar.gz"
  curl -fL --retry 3 -o "$tgz" "https://github.com/3Shain/dxmt/releases/download/$VER/dxmt-$VER-builtin.tar.gz" \
    || die "Tải DXMT lỗi"
  tar -xzf "$tgz" -C "$DL_DIR/dxmt" || die "Giải nén DXMT lỗi"
fi
[[ -f "$SRC/x86_64-unix/winemetal.so" ]] || die "Thiếu $SRC/x86_64-unix/winemetal.so"

# "builtin" build: the DLLs live in Wine's directory and must NOT get a native override.
for a in x86_64-windows i386-windows; do
  for d in "${DLLS[@]}"; do
    [[ -f "$LIB/$a/$d.dll" && ! -f "$LIB/$a/$d.dll.wined3d" ]] && cp -p "$LIB/$a/$d.dll" "$LIB/$a/$d.dll.wined3d"
    cp -f "$SRC/$a/$d.dll" "$LIB/$a/$d.dll"
  done
  cp -f "$SRC/$a/winemetal.dll" "$LIB/$a/winemetal.dll"
done
cp -f "$SRC/x86_64-unix/winemetal.so" "$LIB/x86_64-unix/winemetal.so"
xattr -dr com.apple.quarantine "$LIB" 2>/dev/null || true
if [[ "$PFX" != "-" ]]; then
  mkdir -p "$PFX/drive_c/windows/system32" "$PFX/drive_c/windows/syswow64"
  cp -f "$SRC/x86_64-windows/winemetal.dll" "$PFX/drive_c/windows/system32/winemetal.dll"
  cp -f "$SRC/i386-windows/winemetal.dll" "$PFX/drive_c/windows/syswow64/winemetal.dll"
fi
log "Đã cài DXMT $VER vào $WINE_DIR (ổ C: ảo $PFX)"
