#!/usr/bin/env bash
# Download Wine Staging (prebuilt by Gcenx, github.com/Gcenx/macOS_Wine_builds) into
# $RUNTIME_DIR/wine-staging. Used by the dev build ("staging" backend) and as the source of x86_64 libraries
# (freetype, gnutls, SDL2...) khi build Wine CrossOver (scripts/build-wine-cx.sh).
# The DBox release already bundles Wine; this script is not needed there.
. "$(dirname "$0")/config.sh"

VER="${WINE_STAGING_VERSION:-11.21}"
SHA256="${WINE_STAGING_SHA256:-d7bcd5abf4df27aae397a7898aef074fea4a2e0b51e0a55aa9659517bbf9d452}"
URL="https://github.com/Gcenx/macOS_Wine_builds/releases/download/$VER/wine-staging-$VER-macos-x64.tar.xz"
DEST="$RUNTIME_DIR/wine-staging"
TARBALL="$DL_DIR/wine-staging-$VER.tar.xz"

if [[ -x "$DEST/Wine Staging.app/Contents/Resources/wine/bin/wine" ]]; then
  log "Đã có Wine Staging: $DEST"
  exit 0
fi

if [[ ! -s "$TARBALL" ]]; then
  log "Tải Wine Staging $VER (~230 MB)..."
  curl -fL --retry 3 -o "$TARBALL.part" "$URL" || die "Tải Wine Staging lỗi: $URL"
  mv "$TARBALL.part" "$TARBALL"
fi
got="$(shasum -a 256 "$TARBALL" | awk '{print $1}')"
[[ "$got" == "$SHA256" ]] || die "SHA-256 của $TARBALL không khớp (có $got, cần $SHA256)"

rm -rf "$DEST.new"; mkdir -p "$DEST.new"
tar -xJf "$TARBALL" -C "$DEST.new" || die "Giải nén Wine Staging lỗi"
xattr -dr com.apple.quarantine "$DEST.new" 2>/dev/null || true
rm -rf "$DEST"; mv "$DEST.new" "$DEST"
w="$DEST/Wine Staging.app/Contents/Resources/wine/bin/wine"
[[ -x "$w" ]] || die "Giải nén xong nhưng không thấy $w"
log "Xong: $("$w" --version 2>/dev/null) tại $DEST"
log "Bước tiếp: scripts/create-prefix.sh"
