#!/usr/bin/env bash
# Build QuantumGuard and install it as /Applications/QuantumGuard.app.
# The Rapid Router settings in .env are copied to
# ~/Library/Application Support/QuantumGuard/.env (not into the app bundle).
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release

APP="/Applications/QuantumGuard.app"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
STAGE=$(mktemp -d)/QuantumGuard.app
mkdir -p "$STAGE/Contents/MacOS" "$STAGE/Contents/Resources"
cp target/release/quantumguard "$STAGE/Contents/MacOS/QuantumGuard"
cp assets/icon.icns "$STAGE/Contents/Resources/AppIcon.icns"
cat > "$STAGE/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>QuantumGuard</string>
  <key>CFBundleDisplayName</key><string>QuantumGuard</string>
  <key>CFBundleIdentifier</key><string>com.quantumguard.app</string>
  <key>CFBundleExecutable</key><string>QuantumGuard</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# Ad-hoc signature so macOS runs the locally built app.
codesign --force --deep --sign - "$STAGE" >/dev/null

pkill -x QuantumGuard 2>/dev/null || true
rm -rf "$APP"
mv "$STAGE" "$APP"

if [[ -f .env ]]; then
  CONF="$HOME/Library/Application Support/QuantumGuard"
  mkdir -p "$CONF"
  cp .env "$CONF/.env"
  chmod 600 "$CONF/.env"
fi
echo "Installed $APP"
