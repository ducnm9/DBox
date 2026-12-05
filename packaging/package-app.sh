#!/usr/bin/env bash
# Build DBox.app with the Wine runtime embedded, sign it and wrap it in a DMG.
#
# Usage: packaging/package-app.sh
# Inputs (environment, all optional):
#   RUNTIME_ARCHIVE     path to the runtime .tar.xz (default: dist/<RUNTIME_ASSET>; downloaded from
#                       the GitHub release <RUNTIME_TAG> when missing and GITHUB_REPOSITORY is set)
#   REQUIRE_RUNTIME_SHA 1 = fail unless RUNTIME_SHA256 in release.env matches (CI sets this)
#   SIGN_IDENTITY       codesign identity, e.g. "Developer ID Application: Name (TEAMID)".
#                       Default "-" (ad-hoc: runs locally, Gatekeeper warns on other Macs).
#   NOTARY_PROFILE      notarytool keychain profile; when set (and SIGN_IDENTITY is a Developer ID)
#                       the DMG is notarized and stapled.
#   SKIP_UI_BUILD       1 = reuse ui/src-tauri/target/release/bundle/macos/DBox.app
# Output: dist/DBox-<version>-macos-arm64.dmg and .sha256
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
# shellcheck source=release.env
. "$HERE/release.env"

say() { printf '\033[1;36m[package]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[package] error:\033[0m %s\n' "$*" >&2; exit 1; }

DIST="${DIST_DIR:-$ROOT/dist}"
VERSION="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$ROOT/ui/src-tauri/tauri.conf.json")"
SIGN_IDENTITY="${SIGN_IDENTITY:--}"
RUNTIME_ARCHIVE="${RUNTIME_ARCHIVE:-$DIST/$RUNTIME_ASSET}"
DMG="$DIST/DBox-$VERSION-macos-arm64.dmg"
mkdir -p "$DIST"

# ---- 1. Runtime archive ---------------------------------------------------------
if [[ ! -s "$RUNTIME_ARCHIVE" ]]; then
  [[ -n "${GITHUB_REPOSITORY:-}" ]] || die "no runtime at $RUNTIME_ARCHIVE (run packaging/build-runtime.sh)"
  say "Downloading $RUNTIME_ASSET from release $RUNTIME_TAG"
  gh release download "$RUNTIME_TAG" --repo "$GITHUB_REPOSITORY" --pattern "$RUNTIME_ASSET" --dir "$DIST" --clobber
  RUNTIME_ARCHIVE="$DIST/$RUNTIME_ASSET"
fi
got="$(shasum -a 256 "$RUNTIME_ARCHIVE" | awk '{print $1}')"
if [[ -n "$RUNTIME_SHA256" ]]; then
  [[ "$got" == "$RUNTIME_SHA256" ]] || die "runtime sha256 mismatch: got $got, expected $RUNTIME_SHA256"
elif [[ "${REQUIRE_RUNTIME_SHA:-0}" == 1 ]]; then
  die "RUNTIME_SHA256 is empty in packaging/release.env"
fi
say "Runtime: $RUNTIME_ARCHIVE ($got)"

# ---- 2. App bundle --------------------------------------------------------------
BUILT_APP="$ROOT/ui/src-tauri/target/release/bundle/macos/DBox.app"
if [[ "${SKIP_UI_BUILD:-0}" != 1 ]]; then
  say "Building DBox $VERSION (Tauri)"
  (cd "$ROOT/ui" && npm ci --no-audit --no-fund && npx tauri build --bundles app)
fi
[[ -d "$BUILT_APP" ]] || die "missing $BUILT_APP"

STAGE="$DIST/stage"
APP="$STAGE/DBox.app"
RES="$APP/Contents/Resources"
rm -rf "$STAGE"; mkdir -p "$STAGE"
ditto "$BUILT_APP" "$APP"

say "Embedding scripts, catalog and runtime"
mkdir -p "$RES/scripts" "$RES/apps" "$RES/runtime"
cp "$ROOT"/scripts/*.sh "$RES/scripts/"
cp "$ROOT/apps/catalog.tsv" "$RES/apps/"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$RES/"
tar -xJf "$RUNTIME_ARCHIVE" -C "$RES/runtime"
# App installers (packaging/apps.lock): install right away, no network needed.
bash "$HERE/fetch-apps.sh" "$DIST/apps"
mkdir -p "$RES/apps/installers"
cp "$DIST"/apps/*.exe "$RES/apps/installers/"
ls -d "$RES"/runtime/wine-cx-*/bin/wine >/dev/null || die "runtime archive has no wine-cx-*/bin/wine"
xattr -cr "$APP" 2>/dev/null || true

# ---- 3. Code signing (inside out) -------------------------------------------------
say "Signing with identity '$SIGN_IDENTITY'"
sign_flags=(--force --sign "$SIGN_IDENTITY")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  sign_flags+=(--options runtime --timestamp --entitlements "$HERE/entitlements.plist")
fi
n=0
while IFS= read -r -d '' f; do
  if file -b "$f" | grep -q "Mach-O"; then
    codesign "${sign_flags[@]}" "$f" >/dev/null 2>&1 || die "codesign failed: $f"
    n=$((n + 1))
  fi
done < <(find "$RES/runtime" -type f \( -path "*/bin/*" -o -name "*.dylib" -o -name "*.so" \) -print0)
say "Signed $n runtime binaries"
codesign "${sign_flags[@]}" "$APP"
codesign --verify --strict "$APP" || die "signature verification failed"

# ---- 4. DMG ---------------------------------------------------------------------
say "Creating $(basename "$DMG")"
DMG_DIR="$DIST/dmg-root"
rm -rf "$DMG_DIR"; mkdir -p "$DMG_DIR"
mv "$APP" "$DMG_DIR/"
ln -s /Applications "$DMG_DIR/Applications"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$DMG_DIR/"
cp "$HERE/README-FIRST.txt" "$DMG_DIR/"
rm -f "$DMG"
hdiutil create -volname "DBox $VERSION" -srcfolder "$DMG_DIR" -fs HFS+ -format ULFO -ov "$DMG" >/dev/null
rm -rf "$DMG_DIR" "$STAGE"
[[ "$SIGN_IDENTITY" != "-" ]] && codesign --force --sign "$SIGN_IDENTITY" --timestamp "$DMG"

# ---- 5. Notarization (optional) ----------------------------------------------------
if [[ -n "${NOTARY_PROFILE:-}" && "$SIGN_IDENTITY" != "-" ]]; then
  say "Notarizing (this can take a while)"
  xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG"
fi

(cd "$DIST" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
say "Done: $DMG ($(du -h "$DMG" | cut -f1))"
