#!/usr/bin/env bash
# Builds Tiny3DSBackupManager.app and packs it into a .dmg in ./dist, for the
# processor of the Mac it runs on.
set -euo pipefail
. "$(dirname "$0")/common.sh"
cd "$ROOT"

case "$(uname -m)" in
  arm64) TOOLS=macos-arm64 LABEL=apple-silicon MIN=11.0 ;;
  x86_64) TOOLS=macos-x64 LABEL=intel MIN=10.15 ;;
  *) echo "Unsupported processor: $(uname -m)" >&2; exit 1 ;;
esac

export MACOSX_DEPLOYMENT_TARGET=$MIN
cargo build --release --locked

mkdir -p target/packaging
WORK=$(mktemp -d "$ROOT/target/packaging/macos.XXXXXX")
APP="$WORK/Tiny3DSBackupManager.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/Tiny3DSBackupManager "$APP/Contents/MacOS/"
bash packaging/fetch-tools.sh "$TOOLS" "$APP/Contents/Resources/tools"
cp COPYING "$APP/Contents/Resources/"

ICONS="$WORK/icon.iconset"
mkdir "$ICONS"
for size in 16 32 128 256; do
  sips -z "$size" "$size" crates/gui/assets/icon-256x256.png --out "$ICONS/icon_${size}x${size}.png" >/dev/null
done
iconutil -c icns "$ICONS" -o "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Tiny3DSBackupManager</string>
  <key>CFBundleIdentifier</key><string>io.github.space-raler.Tiny3DSBackupManager</string>
  <key>CFBundleExecutable</key><string>Tiny3DSBackupManager</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>$MIN</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSRemovableVolumesUsageDescription</key>
  <string>Manages the files on your 3DS SD card.</string>
</dict>
</plist>
PLIST

# ad-hoc signature: needed to run on Apple silicon, not a paid developer signature
codesign --force --sign - "$APP/Contents/Resources/tools/rom-converto"
codesign --force --sign - "$APP/Contents/Resources/tools/makerom"
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"

mkdir -p dist "$WORK/dmg"
cp -R "$APP" "$WORK/dmg/"
ln -s /Applications "$WORK/dmg/Applications"
hdiutil create -volname Tiny3DSBackupManager -srcfolder "$WORK/dmg" -ov -format UDZO \
  "dist/Tiny3DSBackupManager-$VERSION-macos-$LABEL.dmg"
