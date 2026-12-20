#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
app=dist/SerpVista.app
mkdir -p "$app/Contents/"{MacOS,Resources} dist/AppIcon.iconset
swift mac/Icon.swift dist/AppIcon.iconset
iconutil -c icns dist/AppIcon.iconset -o "$app/Contents/Resources/AppIcon.icns"
cp target/release/serpvista "$app/Contents/MacOS/SerpVista"
swiftc -O mac/Browser.swift -o "$app/Contents/MacOS/Browser"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>SerpVista</string>
<key>CFBundleIdentifier</key><string>com.dovaldev.serpvista</string>
<key>CFBundleName</key><string>SerpVista</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force -s - "$app/Contents/MacOS/Browser"
codesign --force -s - "$app"
codesign --verify --deep --strict "$app"
