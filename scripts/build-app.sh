#!/usr/bin/env bash
# Đóng gói thành <APP_NAME>.app để kéo vào Applications và bật như app Mac.
# Bản dev: launcher trỏ về scripts trong repo này.
. "$(dirname "$0")/config.sh"

APP_BUNDLE="$DIST_DIR/$APP_NAME.app"
MACOS_DIR="$APP_BUNDLE/Contents/MacOS"
RES_DIR="$APP_BUNDLE/Contents/Resources"

log "Dựng bundle: $APP_BUNDLE"
rm -rf "$APP_BUNDLE"
mkdir -p "$MACOS_DIR" "$RES_DIR"

# ---- Info.plist ------------------------------------------------------------
cat > "$APP_BUNDLE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>            <string>$APP_NAME</string>
  <key>CFBundleDisplayName</key>     <string>$APP_NAME</string>
  <key>CFBundleIdentifier</key>      <string>local.macoswin.$APP_NAME</string>
  <key>CFBundleVersion</key>         <string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundlePackageType</key>     <string>APPL</string>
  <key>CFBundleExecutable</key>      <string>launcher</string>
  <key>CFBundleIconFile</key>        <string>AppIcon</string>
  <key>LSMinimumSystemVersion</key>  <string>14.0</string>
  <key>NSHighResolutionCapable</key> <true/>
</dict>
</plist>
EOF

# ---- launcher executable ---------------------------------------------------
# Trỏ về repo để một nguồn script duy nhất; bản release sau sẽ nhúng runtime.
cat > "$MACOS_DIR/launcher" <<EOF
#!/usr/bin/env bash
# Launcher sinh tự động bởi build-app.sh ($(date))
export ROOT_DIR="$ROOT_DIR"
export APP_NAME="$APP_NAME"
export WINE_BACKEND="$WINE_BACKEND"
export WIN_DESKTOP_RES="$WIN_DESKTOP_RES"
exec "$ROOT_DIR/scripts/run-desktop.sh"
EOF
chmod +x "$MACOS_DIR/launcher"

# ---- icon (nếu có) ---------------------------------------------------------
if [[ -f "$ROOT_DIR/assets/AppIcon.icns" ]]; then
  cp "$ROOT_DIR/assets/AppIcon.icns" "$RES_DIR/AppIcon.icns"
else
  warn "Chưa có assets/AppIcon.icns — app dùng icon mặc định."
fi

log "Xong: $APP_BUNDLE"
log "Mở thử:  open \"$APP_BUNDLE\""
log "Cài đặt: kéo vào thư mục Applications."
