#!/bin/sh
# Installs or updates the Blood version of Threadlane: the app on a Mac with Apple silicon, or one
# program with a launcher on Linux. It sits beside the Rust app and touches none of its files.
# Env: THREADLANE_BIN_DIR (default ~/.local/bin), THREADLANE_APP_DIR (default ~/Applications, macOS only).
set -eu

releases=https://github.com/wheregmis/threadlane/releases
apps="${THREADLANE_APP_DIR:-$HOME/Applications}"
bin="${THREADLANE_BIN_DIR:-$HOME/.local/bin}"
name="Threadlane Blood.app"
die() { echo "install.sh: $*" >&2; exit 1; }

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 15 ] || die "macOS 15 or later is required"
    key=macos_arm64 file=macos-arm64.zip into=$apps ;;
  Linux-x86_64) key=linux_x86_64 file=linux-x86_64.tar.gz into=$bin ;;
  Linux-aarch64) key=linux_arm64 file=linux-arm64.tar.gz into=$bin ;;
  *) die "only Macs with Apple silicon, and Linux on x86_64 or arm64, are supported" ;;
esac

mkdir -p "$into" "$bin"
# Beside the program, so that the last step is a rename on one disk.
tmp=$(mktemp -d "$into/.threadlane-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM

field() { sed -n "s/.*\"$1\": *\"\([^\"]*\)\".*/\1/p" "$tmp/release"; }
curl -fsSL -o "$tmp/release" "${THREADLANE_RELEASES:-$releases/latest/download}/threadlane-blood-update.json" || die "cannot find a release"
version=$(field version)
want=$(field "$key")
case "$version" in *[!0-9.]* | "") die "the release has no valid version" ;; esac
[ -n "$want" ] || die "version $version has no package for this machine"

echo "Downloading Threadlane $version..."
curl -fSL --progress-bar -o "$tmp/package" "${THREADLANE_RELEASES:-$releases/download/v$version}/Threadlane-Blood-$version-$file" || die "download failed"
if [ "$key" = macos_arm64 ]; then got=$(shasum -a 256 "$tmp/package"); else got=$(sha256sum "$tmp/package"); fi
[ "${got%% *}" = "$want" ] || die "the download does not match the release"

if [ "$key" != macos_arm64 ]; then
  tar -xzf "$tmp/package" -C "$tmp" threadlane-blood threadlane-blood.png || die "the download is damaged"
  if ! "$tmp/threadlane-blood" --version >/dev/null 2>"$tmp/error"; then
    cat "$tmp/error" >&2
    die "this system lacks something the program needs. It needs glibc 2.38 or later, and on Debian or Ubuntu these packages: libwayland-client0 libxkbcommon0 libxcb1 libharfbuzz0b libfontconfig1 libfreetype6"
  fi
  mv "$tmp/threadlane-blood" "$bin/threadlane-blood"
  # Path=/ makes the window open the project added last. Its window class is its title in lower case.
  share="${XDG_DATA_HOME:-$HOME/.local/share}"
  mkdir -p "$share/applications" "$share/icons/hicolor/256x256/apps"
  mv "$tmp/threadlane-blood.png" "$share/icons/hicolor/256x256/apps/"
  cat > "$share/applications/threadlane-blood.desktop" <<LAUNCHER
[Desktop Entry]
Type=Application
Name=Threadlane Blood
Comment=Give coding agents tasks and review their work
Exec="$bin/threadlane-blood"
Path=/
Icon=threadlane-blood
Categories=Development;
StartupWMClass=threadlane
LAUNCHER
  echo "Installed $bin/threadlane-blood, and Threadlane Blood in the application menu"
  [ -x /usr/bin/bwrap ] || echo "Claude and OpenCode also need the package bubblewrap here, which keeps them to their copy of a project."
  exit 0
fi

ditto -x -k "$tmp/package" "$tmp/new"
codesign --verify --strict "$tmp/new/$name" || die "the app is damaged"
if [ -e "$apps/$name" ]; then mv "$apps/$name" "$tmp/old"; fi
mv "$tmp/new/$name" "$apps/$name" || { [ ! -e "$tmp/old" ] || mv "$tmp/old" "$apps/$name"; die "cannot install into $apps"; }
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane-blood"
echo "Installed $apps/$name and $bin/threadlane-blood"
