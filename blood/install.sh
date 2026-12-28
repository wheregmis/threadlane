#!/bin/sh
# Installs or updates the Blood version of Threadlane on a Mac with Apple silicon.
# It sits beside the Rust app and touches none of its files.
# Env: THREADLANE_BIN_DIR (default ~/.local/bin), THREADLANE_APP_DIR (default ~/Applications).
set -eu

base="${THREADLANE_RELEASES:-https://github.com/wheregmis/threadlane/releases/download/blood}"
apps="${THREADLANE_APP_DIR:-$HOME/Applications}"
bin="${THREADLANE_BIN_DIR:-$HOME/.local/bin}"
name="Threadlane Blood.app"
die() { echo "install.sh: $*" >&2; exit 1; }

[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || die "only Macs with Apple silicon are supported"
[ "$(sw_vers -productVersion | cut -d. -f1)" -ge 15 ] || die "macOS 15 or later is required"

mkdir -p "$apps" "$bin"
# Beside the app, so that the last step is a rename on one disk.
tmp=$(mktemp -d "$apps/.threadlane-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM

curl -fsSL -o "$tmp/release" "$base/threadlane-blood-update.json" || die "cannot find a release"
version=$(plutil -extract version raw -o - "$tmp/release") || die "the release cannot be read"
want=$(plutil -extract macos_arm64 raw -o - "$tmp/release") || die "the release cannot be read"
case "$version" in *[!0-9.]* | "") die "the release has no valid version" ;; esac

echo "Downloading Threadlane $version..."
curl -fSL --progress-bar -o "$tmp/app.zip" "$base/Threadlane-Blood-$version-macos-arm64.zip" || die "download failed"
[ "$(shasum -a 256 "$tmp/app.zip" | cut -d' ' -f1)" = "$want" ] || die "the download does not match the release"
ditto -x -k "$tmp/app.zip" "$tmp/new"
codesign --verify --strict "$tmp/new/$name" || die "the app is damaged"

if [ -e "$apps/$name" ]; then mv "$apps/$name" "$tmp/old"; fi
mv "$tmp/new/$name" "$apps/$name" || { [ ! -e "$tmp/old" ] || mv "$tmp/old" "$apps/$name"; die "cannot install into $apps"; }
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane-blood"
echo "Installed $apps/$name and $bin/threadlane-blood"
