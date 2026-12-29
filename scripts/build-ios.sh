#!/bin/sh
# Builds Threadlane for the iOS Simulator on Apple silicon as "blood/Threadlane-iOS.app".
#
#   scripts/build-ios.sh
#   MODE=--dev OUT=/tmp/Test.app scripts/build-ios.sh    # builds faster, runs slower
set -eu

cd "$(dirname "$0")/.."
app="${OUT:-blood/Threadlane-iOS.app}"
case "$app" in *.app) ;; *) echo "OUT must end in .app" >&2; exit 2 ;; esac
case "$app" in /*) ;; *) app="$PWD/$app" ;; esac
version=$(sed -n 's/^    version: "\(.*\)"$/\1/p' blood/package.blood)
export BLOOD_CC="${BLOOD_CC:-/usr/bin/clang}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cd blood
blood pkg fetch
blood build threadlane.phone_open "${MODE:---release}" --emit staticlib --target ios-sim-arm64 --emit-header "$work/BloodApp.h" -o "$work/libthreadlane.a"
# Blood's own UIKit host and renderer come with its ui package, in the version of package.lock.
hash=$(awk '/hash:/ { h = $2 } $1 == "path:" && $2 == "\"pkg/ui\"" { print h }' package.lock | sed 's/.*blake3:\([0-9a-f]*\).*/\1/')
ui="${BLOOD_PKG_CACHE:-$HOME/.cache/blood/v1/pkgs}/$hash"
[ -n "$hash" ] && [ -f "$ui/ios/BloodViewController.m" ] || { echo "Blood's ui package has no iOS host in $ui" >&2; exit 1; }

rm -rf "$app"
mkdir -p "$app"
xcrun --sdk iphonesimulator clang -std=c23 -fobjc-arc -O2 -target arm64-apple-ios18.0-simulator \
    -I "$work" -I "$ui" -I "$ui/ios" -I "$ui/mac" \
    ../ios/main.m "$ui/ios/BloodViewController.m" "$ui/mac/metal_mac.m" "$work/libthreadlane.a" \
    -framework UIKit -framework Metal -framework QuartzCore -framework CoreText -framework CoreGraphics \
    -framework ImageIO -framework UniformTypeIdentifiers -framework CoreVideo -framework IOSurface -framework Security \
    -o "$app/Threadlane"
cp ../ios/Info.plist "$app/Info.plist"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Info.plist"
codesign --force --sign - "$app"
echo "$app"
