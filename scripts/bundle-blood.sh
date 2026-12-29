#!/bin/sh
# Builds the Blood app and wraps it as "blood/Threadlane.app". macOS shows
# notifications only from an app bundle.
#
#   scripts/bundle-blood.sh
#   SIGN="Developer ID Application: …" scripts/bundle-blood.sh
#   BUNDLE_ID=dev.example.test OUT=/tmp/Test.app scripts/bundle-blood.sh
set -eu

cd "$(dirname "$0")/.."
# Kept from when the app was called Threadlane Blood, so that macOS sees the same app.
id="${BUNDLE_ID:-dev.threadlane.blood}"
app="${OUT:-blood/Threadlane.app}"
# Without an identity, macOS may ask for notification permission again after a rebuild.
sign="${SIGN:--}"
version=$(sed -n 's/^    version: "\(.*\)"$/\1/p' blood/package.blood)
make build
# The updater compares this number, so both must agree.
[ "$(blood/threadlane --version)" = "$version" ] || { echo "VERSION in blood/updates.blood is not $version" >&2; exit 1; }

case "$app" in *.app) ;; *) echo "OUT must end in .app" >&2; exit 2 ;; esac
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp blood/threadlane blood/threadlane-phone-relay "$app/Contents/MacOS/"
cp blood/Threadlane.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>$id</string>
    <key>CFBundleName</key>
    <string>Threadlane</string>
    <key>CFBundleIconFile</key>
    <string>Threadlane.icns</string>
    <key>CFBundleExecutable</key>
    <string>threadlane</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>15.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"
codesign --force --sign "$sign" "$app/Contents/MacOS/threadlane-phone-relay"
codesign --force --sign "$sign" "$app"
codesign --verify --strict "$app"
echo "$app"
