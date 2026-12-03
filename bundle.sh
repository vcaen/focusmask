#!/bin/sh
# Build focusmask and install it as /Applications/focusmask.app (menu bar only, no Dock icon).
set -e
cd "$(dirname "$0")"
cargo build --release
APP=/Applications/focusmask.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/focusmask "$APP/Contents/MacOS/focusmask"
cp icon/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>focusmask</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>local.focusmask</string>
  <key>CFBundleName</key><string>focusmask</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSUIElement</key><true/>
</dict></plist>
EOF
# A stable certificate keeps the Screen Recording permission across rebuilds; ad hoc signing (-s -) loses it.
if security find-identity -v -p codesigning | grep -q '"focusmask dev"'; then
  codesign --force -s "focusmask dev" "$APP"
else
  codesign --force -s - "$APP"
fi
echo "Installed $APP"
