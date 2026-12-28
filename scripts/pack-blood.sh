#!/bin/sh
# Zips a built app and writes the manifest that updates and install.sh read.
#   scripts/pack-blood.sh "blood/Threadlane Blood.app" OUT_DIR
set -eu
app=$1
out=$2
version=$("$app/Contents/MacOS/threadlane" --version)
zip="$out/Threadlane-Blood-$version-macos-arm64.zip"
mkdir -p "$out"
ditto -c -k --keepParent "$app" "$zip"
printf '{"version": "%s", "macos_arm64": "%s"}\n' "$version" "$(shasum -a 256 "$zip" | cut -d' ' -f1)" > "$out/threadlane-blood-update.json"
