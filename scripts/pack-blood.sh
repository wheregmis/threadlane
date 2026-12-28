#!/bin/sh
# Packs a build for a release, and writes the manifest that updates and install.sh read.
#   scripts/pack-blood.sh "blood/Threadlane Blood.app" OUT_DIR    on macOS
#   scripts/pack-blood.sh blood/threadlane OUT_DIR                on Linux
#   scripts/pack-blood.sh --manifest OUT_DIR                      once all three archives are in OUT_DIR
set -eu
out=$2
mkdir -p "$out"
if [ "$1" = --manifest ]; then
  cd "$out"
  set -- Threadlane-Blood-*-macos-arm64.zip
  version=${1#Threadlane-Blood-}
  version=${version%-macos-arm64.zip}
  # Fails if an archive is missing or has another version.
  sum() { [ -f "$1" ] || { echo "$1 is missing" >&2; exit 1; }; openssl dgst -sha256 -r "$1" | cut -d' ' -f1; }
  mac=$(sum "Threadlane-Blood-$version-macos-arm64.zip")
  x86=$(sum "Threadlane-Blood-$version-linux-x86_64.tar.gz")
  arm=$(sum "Threadlane-Blood-$version-linux-arm64.tar.gz")
  printf '{"version": "%s", "macos_arm64": "%s", "linux_x86_64": "%s", "linux_arm64": "%s"}\n' "$version" "$mac" "$x86" "$arm" > threadlane-blood-update.json
elif [ "$(uname -s)" = Darwin ]; then
  version=$("$1/Contents/MacOS/threadlane" --version)
  ditto -c -k --keepParent "$1" "$out/Threadlane-Blood-$version-macos-arm64.zip"
else
  version=$("$1" --version)
  # The updater compares this number, so both must agree.
  [ "$version" = "$(sed -n 's/^    version: "\(.*\)"$/\1/p' "$(dirname "$0")/../blood/package.blood")" ] || { echo "VERSION in blood/updates.blood is not the one in package.blood" >&2; exit 1; }
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  install -m 755 "$1" "$tmp/threadlane-blood"
  install -m 644 "$(dirname "$0")/../blood/icon.png" "$tmp/threadlane-blood.png"
  machine=$(uname -m)
  [ "$machine" != aarch64 ] || machine=arm64
  tar -czf "$out/Threadlane-Blood-$version-linux-$machine.tar.gz" -C "$tmp" threadlane-blood threadlane-blood.png
fi
