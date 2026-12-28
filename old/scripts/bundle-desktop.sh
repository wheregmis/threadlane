#!/bin/sh
# Builds the desktop app and wraps it as target/Threadlane.app, ad-hoc
# signed. macOS shows notifications only from an app bundle.
#
#   scripts/bundle-desktop.sh            # release build
#   PROFILE=debug scripts/bundle-desktop.sh
#   CARGO=scripts/forge.sh BUILD_FLAGS=--llvm scripts/bundle-desktop.sh
set -eu

cd "$(dirname "$0")/.."
profile="${PROFILE:-release}"
cargo="${CARGO:-cargo}"
# Extra build flags, unquoted on purpose so several can be given.
flags="${BUILD_FLAGS:-}"
package_id=$("$cargo" pkgid --locked -p threadlane-desktop)
version=${package_id##*#}
version=${version##*@}
if [ "$profile" = release ]; then
    "$cargo" build --locked --release $flags -p threadlane-desktop -p threadlane-hub -p threadlane-client
else
    "$cargo" build --locked $flags -p threadlane-desktop -p threadlane-hub -p threadlane-client
fi

target_dir="${CARGO_TARGET_DIR:-target}"
app="$target_dir/Threadlane.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp crates/threadlane-desktop/resources/Threadlane.icns "$app/Contents/Resources/"
cp "$target_dir/$profile/threadlane-desktop" "$app/Contents/MacOS/threadlane-desktop"
# The app starts this hub for the spaces it creates.
cp "$target_dir/$profile/threadlane-hub" "$app/Contents/MacOS/threadlane-hub"
# On start the app brings the CLI that install.sh put in ~/.local/bin to this one.
cp "$target_dir/$profile/threadlane" "$app/Contents/MacOS/threadlane"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.threadlane.desktop</string>
    <key>CFBundleName</key>
    <string>Threadlane</string>
    <key>CFBundleIconFile</key>
    <string>Threadlane.icns</string>
    <key>CFBundleExecutable</key>
    <string>threadlane-desktop</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
echo "$app"
