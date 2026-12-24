#!/bin/bash
# Packs the two builds into PhitPup.app, for Macs with Apple or Intel chips.
# Signed only "ad hoc" (no Apple Developer account): macOS asks about it
# once, and may ask for the Accessibility permission again after an update.
set -euo pipefail
out=$1
app=$out/PhitPup.app/Contents
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/phitpup-mac/Cargo.toml)
mkdir -p "$app/MacOS" "$app/Resources"
lipo -create -output "$app/MacOS/phitpup-mac" target/{aarch64,x86_64}-apple-darwin/release/phitpup-mac
cp crates/phitpup-mac/page/index.html assets/fonts/* "$app/Resources"
cp assets/icon/phitpup.svg "$app/Resources/icon.svg"
sips -s format icns assets/icon/phitpup-512.png --out "$app/Resources/PhitPup.icns" > /dev/null
cat > "$app/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>studio.sakudone.phitpup</string>
<key>CFBundleName</key><string>PhitPup</string>
<key>CFBundleExecutable</key><string>phitpup-mac</string>
<key>CFBundleIconFile</key><string>PhitPup</string>
<key>ATSApplicationFontsPath</key><string>.</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
plutil -lint "$app/Info.plist"
codesign --force --sign - "$out/PhitPup.app"
codesign --verify --strict "$out/PhitPup.app"
ditto -c -k --keepParent "$out/PhitPup.app" "$out/PhitPup-mac-trial.zip"
