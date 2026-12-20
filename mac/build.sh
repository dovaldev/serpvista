#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
app=dist/SerpVista.app
mkdir -p "$app/Contents/"{MacOS,Resources} dist/AppIcon.iconset
swift mac/Icon.swift dist/AppIcon.iconset
cp dist/AppIcon.iconset/icon_128x128.png "$app/Contents/Resources/Logo.png"
iconutil -c icns dist/AppIcon.iconset -o "$app/Contents/Resources/AppIcon.icns"
cp target/release/serpvista "$app/Contents/MacOS/SerpVista"
helper="$app/Contents/Helpers/SerpVista Google.app"
mkdir -p "$helper/Contents/"{MacOS,Resources}
swiftc -O mac/Browser.swift -o "$helper/Contents/MacOS/Browser"
cp "$app/Contents/Resources/AppIcon.icns" "$helper/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>SerpVista</string>
<key>CFBundleIdentifier</key><string>com.dovaldev.serpvista</string>
<key>CFBundleName</key><string>SerpVista</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>2</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp "$app/Contents/Info.plist" "$helper/Contents/"
plutil -replace CFBundleIdentifier -string com.dovaldev.serpvista.google "$helper/Contents/Info.plist"
plutil -replace CFBundleExecutable -string Browser "$helper/Contents/Info.plist"
plutil -replace CFBundleName -string "SerpVista Google" "$helper/Contents/Info.plist"
plutil -insert LSUIElement -bool YES "$helper/Contents/Info.plist"
codesign --force -s - "$helper"
status="$app/Contents/Helpers/SerpVista Menu.app"
mkdir -p "$status/Contents/"{MacOS,Resources}
swiftc -O -target "$(uname -m)-apple-macosx14.0" mac/Status.swift -o "$status/Contents/MacOS/Status"
cp "$helper/Contents/Info.plist" "$status/Contents/"
cp "$app/Contents/Resources/AppIcon.icns" "$status/Contents/Resources/"
plutil -replace CFBundleIdentifier -string com.dovaldev.serpvista.menu "$status/Contents/Info.plist"
plutil -replace CFBundleExecutable -string Status "$status/Contents/Info.plist"
plutil -replace CFBundleName -string "SerpVista Menu" "$status/Contents/Info.plist"
codesign --force -s - "$status"
swiftc -O mac/Assistant.swift -o "$app/Contents/MacOS/Assistant"
codesign --force -s - "$app/Contents/MacOS/Assistant"
codesign --force -s - "$app"
codesign --verify --deep --strict "$app"
