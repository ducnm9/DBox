#!/usr/bin/env bash
# Build the Wine runtime that ships inside DBox.app:
#   Wine built from the CrossOver sources (scripts/build-wine-cx.sh) + DXMT + Wine Gecko/Mono.
#
# Usage: packaging/build-runtime.sh [--reuse]
#   --reuse   package the already-built runtime/wine-cx-<CX_VERSION> instead of rebuilding it
#             (the full build takes 30-60 minutes).
# Output: dist/<RUNTIME_ASSET> and dist/<RUNTIME_ASSET>.sha256
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
# shellcheck source=release.env
. "$HERE/release.env"

reuse=0
[[ "${1:-}" == "--reuse" ]] && reuse=1

RUNTIME_DIR="${RUNTIME_DIR:-$ROOT/runtime}"
DIST="${DIST_DIR:-$ROOT/dist}"
BUILT="$RUNTIME_DIR/wine-cx-$CX_VERSION"
STAGE="$DIST/runtime-stage"
NAME="wine-cx-$CX_VERSION"
export WINE_STAGING_VERSION WINE_STAGING_SHA256 RUNTIME_DIR

say() { printf '\033[1;36m[runtime]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[runtime] error:\033[0m %s\n' "$*" >&2; exit 1; }

mkdir -p "$DIST"

if (( ! reuse )) || [[ ! -x "$BUILT/bin/wine" ]]; then
  # Wine Staging provides the x86_64 support libraries the CrossOver build links against.
  bash "$ROOT/scripts/setup-wine.sh"
  bash "$ROOT/scripts/build-wine-cx.sh" "$CX_VERSION" || die "Wine build failed (see log/build-wine-cx.log)"
fi
[[ -x "$BUILT/bin/wine" ]] || die "missing $BUILT/bin/wine"

say "Staging a clean copy of $BUILT"
rm -rf "$STAGE"; mkdir -p "$STAGE"
ditto "$BUILT" "$STAGE/$NAME"

say "Installing DXMT $DXMT_VERSION"
bash "$ROOT/scripts/install-dxmt.sh" "$STAGE/$NAME" - "$DXMT_VERSION"
[[ -f "$STAGE/$NAME/lib/wine/x86_64-unix/winemetal.so" ]] || die "DXMT was not installed"

wine_ver="$("$STAGE/$NAME/bin/wine" --version 2>/dev/null || echo unknown)"
cat > "$STAGE/$NAME/DBOX_RUNTIME" <<EOF
id=$RUNTIME_ID
wine=$wine_ver (CrossOver sources $CX_VERSION)
dxmt=$DXMT_VERSION
gecko=$(ls "$STAGE/$NAME/share/wine/gecko" 2>/dev/null | tr '\n' ' ')
mono=$(ls "$STAGE/$NAME/share/wine/mono" 2>/dev/null | tr '\n' ' ')
built=$(date -u +%Y-%m-%dT%H:%M:%SZ)
EOF
xattr -cr "$STAGE/$NAME" 2>/dev/null || true

say "Compressing $RUNTIME_ASSET (several minutes)"
rm -f "$DIST/$RUNTIME_ASSET"
tar -C "$STAGE" -cf - "$NAME" | xz -T0 -6 > "$DIST/$RUNTIME_ASSET"
(cd "$DIST" && shasum -a 256 "$RUNTIME_ASSET" > "$RUNTIME_ASSET.sha256")
rm -rf "$STAGE"
say "Done: $DIST/$RUNTIME_ASSET ($(du -h "$DIST/$RUNTIME_ASSET" | cut -f1))"
say "sha256: $(cut -d' ' -f1 "$DIST/$RUNTIME_ASSET.sha256")  (put it in packaging/release.env)"
