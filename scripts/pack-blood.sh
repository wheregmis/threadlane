#!/bin/sh
# Packs a build for a release, and writes the manifests that updates and install.sh read.
#   scripts/pack-blood.sh blood/Threadlane.app OUT_DIR    on macOS
#   scripts/pack-blood.sh blood/threadlane OUT_DIR        on Linux
#   scripts/pack-blood.sh --manifest OUT_DIR              once all archives are in OUT_DIR
# Everything is there twice. Version 0.2.0 and earlier update only from archives, a manifest and contents with
# "Blood" in their names, so that set can go once nobody has those versions any more.
set -eu
out=$2
mkdir -p "$out"
if [ "$1" = --manifest ]; then
  cd "$out"
  set -- Threadlane-[0-9]*-macos-arm64.zip
  version=${1#Threadlane-}
  version=${version%-macos-arm64.zip}
  # Fails if an archive is missing or has another version.
  sum() { [ -f "$1" ] || { echo "$1 is missing" >&2; exit 1; }; openssl dgst -sha256 -r "$1" | cut -d' ' -f1; }
  manifest() {
    mac=$(sum "$1-$version-macos-arm64.zip")
    x86=$(sum "$1-$version-linux-x86_64.tar.gz")
    arm=$(sum "$1-$version-linux-arm64.tar.gz")
    printf '{"version": "%s", "macos_arm64": "%s", "linux_x86_64": "%s", "linux_arm64": "%s"}\n' "$version" "$mac" "$x86" "$arm" > "$2"
  }
  manifest Threadlane threadlane-release.json
  manifest Threadlane-Blood threadlane-blood-update.json
  exit 0
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
if [ "$(uname -s)" = Darwin ]; then
  version=$("$1/Contents/MacOS/threadlane" --version)
  # The signature does not cover the name of the folder.
  for name in Threadlane "Threadlane Blood"; do
    ditto "$1" "$tmp/$name.app"
    codesign --verify --strict "$tmp/$name.app"
    ditto -c -k --keepParent "$tmp/$name.app" "$out/$(echo "$name" | tr ' ' -)-$version-macos-arm64.zip"
  done
else
  version=$("$1" --version)
  # The updater compares this number, so both must agree.
  [ "$version" = "$(sed -n 's/^    version: "\(.*\)"$/\1/p' "$(dirname "$0")/../blood/package.blood")" ] || { echo "VERSION in blood/updates.blood is not the one in package.blood" >&2; exit 1; }
  machine=$(uname -m)
  [ "$machine" != aarch64 ] || machine=arm64
  for name in threadlane threadlane-blood; do
    install -m 755 "$1" "$tmp/$name"
    install -m 644 "$(dirname "$0")/../blood/icon.png" "$tmp/$name.png"
  done
  tar -czf "$out/Threadlane-$version-linux-$machine.tar.gz" -C "$tmp" threadlane threadlane.png
  tar -czf "$out/Threadlane-Blood-$version-linux-$machine.tar.gz" -C "$tmp" threadlane-blood threadlane-blood.png
fi
