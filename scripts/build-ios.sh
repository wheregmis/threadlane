#!/bin/sh
# Builds Threadlane for the iOS Simulator on Apple silicon as "blood/Threadlane-iOS.app", or with TEAM for an iPhone.
#
#   scripts/build-ios.sh
#   MODE=--dev OUT=/tmp/Test.app scripts/build-ios.sh    # builds faster, runs slower
#   TEAM=ABCDE12345 PROFILE=my.mobileprovision scripts/build-ios.sh    # signed for the iPhones in the profile
set -eu

cd "$(dirname "$0")/.."
app="${OUT:-blood/Threadlane-iOS.app}"
case "$app" in *.app) ;; *) echo "OUT must end in .app" >&2; exit 2 ;; esac
case "$app" in /*) ;; *) app="$PWD/$app" ;; esac
version=$(sed -n 's/^    version: "\(.*\)"$/\1/p' blood/package.blood)
export BLOOD_CC="${BLOOD_CC:-/usr/bin/clang}"
if [ -z "${BLOOD_CACHE_DIR:-}" ]; then
    BLOOD_CACHE_DIR=$(python3 -B scripts/blood_cache.py path --owned) || exit 1
    export BLOOD_CACHE_DIR
fi
: "${BLOOD_PKG_CACHE:=$BLOOD_CACHE_DIR/v1/pkgs}"
export BLOOD_PKG_CACHE
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

if [ -n "${TEAM:-}" ]; then
    set --
    sdk=iphoneos target=ios-arm64 triple=arm64-apple-ios18.0
    [ -f "${PROFILE:-}" ] || { echo "PROFILE must name a provisioning profile" >&2; exit 2; }
    security cms -D -i "$PROFILE" >"$work/profile.plist"
    plutil -extract Entitlements xml1 -o "$work/entitlements" "$work/profile.plist"
    id=$(plutil -extract application-identifier raw "$work/entitlements")
    case "$id" in *"*") echo "PROFILE must be for one app, not a wildcard" >&2; exit 2 ;; "$TEAM".*) bundle=${id#"$TEAM".} ;; *) echo "PROFILE is not of the team $TEAM" >&2; exit 2 ;; esac
    # The certificate in the profile that this Mac has the key of.
    plutil -extract DeveloperCertificates.0 raw "$work/profile.plist" | base64 -d >"$work/certificate"
    sign=$(openssl x509 -inform der -in "$work/certificate" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g')
else
    sdk=iphonesimulator target=ios-sim-arm64 triple=arm64-apple-ios18.0-simulator sign=- bundle=
    # Without a name of its own the app gets no Keychain. The Simulator reads it from the program, not from the signature.
    plutil -create xml1 "$work/entitlements"
    plutil -insert application-identifier -string "$(plutil -extract CFBundleIdentifier raw ios/Info.plist)" "$work/entitlements"
    set -- -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker "$work/entitlements"
fi

cd blood
blood pkg fetch
blood build threadlane.phone_open "${MODE:---release}" --emit staticlib --target "$target" --emit-header "$work/BloodApp.h" -o "$work/libthreadlane.a"
# Blood's own UIKit host and renderer come with its ui package, in the version of package.lock.
hash=$(awk '/hash:/ { h = $2 } $1 == "path:" && $2 == "\"pkg/ui\"" { print h }' ../package.lock | sed 's/.*blake3:\([0-9a-f]*\).*/\1/')
ui="${BLOOD_PKG_CACHE:-$HOME/.cache/blood/v1/pkgs}/$hash"
[ -n "$hash" ] && [ -f "$ui/ios/BloodViewController.m" ] || { echo "Blood's ui package has no iOS host in $ui" >&2; exit 1; }

rm -rf "$app"
mkdir -p "$app"
for file in ../ios/main.m "$ui/ios/BloodViewController.m" "$ui/mac/metal_mac.m"; do
    xcrun --sdk "$sdk" clang -std=c23 -fobjc-arc -O2 -target "$triple" -I "$work" -I "$ui" -I "$ui/ios" -I "$ui/mac" -c "$file" -o "$work/$(basename "$file").o"
done
xcrun --sdk "$sdk" swiftc -swift-version 5 -O -target "$triple" -parse-as-library -module-name PhoneRelay \
    ../ios/Relay.swift ../ios/Pairing.swift "$work"/*.o "$work/libthreadlane.a" \
    -framework UIKit -framework Metal -framework QuartzCore -framework CoreText -framework CoreGraphics \
    -framework ImageIO -framework UniformTypeIdentifiers -framework CoreVideo -framework IOSurface -framework Security -framework VisionKit -framework AVFoundation \
    "$@" -o "$app/Threadlane"
cp ../ios/Info.plist "$app/Info.plist"
# The icon of the Mac app, with its corners filled, since iOS rounds them itself.
xcrun actool ../ios/Assets.xcassets --compile "$app" --platform "$sdk" --minimum-deployment-target 18.0 \
    --target-device iphone --app-icon AppIcon --output-partial-info-plist "$work/icon.plist" >"$work/actool" || { cat "$work/actool" >&2; exit 1; }
/usr/libexec/PlistBuddy -c "Merge $work/icon.plist" "$app/Info.plist"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Info.plist"
if [ -n "$bundle" ]; then
    plutil -replace CFBundleIdentifier -string "$bundle" "$app/Info.plist"
    cp "$PROFILE" "$app/embedded.mobileprovision"
    codesign --force --sign "$sign" --entitlements "$work/entitlements" "$app"
else codesign --force --sign - "$app"; fi
echo "$app"
