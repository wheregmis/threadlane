#!/bin/sh
# Installs or updates Threadlane: the app on a Mac with Apple silicon, or one program with a launcher on Linux.
# It stops if the Rust app, which has the same names, is there.
# Env: THREADLANE_BIN_DIR (default ~/.local/bin), THREADLANE_APP_DIR (default ~/Applications, macOS only).
set -eu

releases=https://github.com/wheregmis/threadlane/releases
apps="${THREADLANE_APP_DIR:-$HOME/Applications}"
bin="${THREADLANE_BIN_DIR:-$HOME/.local/bin}"
name="Threadlane.app"
# What the app was called up to version 0.2.0.
was="Threadlane Blood.app"
die() { echo "install.sh: $*" >&2; exit 1; }

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 15 ] || die "macOS 15 or later is required"
    key=macos_arm64 file=macos-arm64.zip into=$apps ;;
  Linux-x86_64) key=linux_x86_64 file=linux-x86_64.tar.gz into=$bin ;;
  Linux-aarch64) key=linux_arm64 file=linux-arm64.tar.gz into=$bin ;;
  *) die "only Macs with Apple silicon, and Linux on x86_64 or arm64, are supported" ;;
esac

rust() { die "the older Rust version of Threadlane is at $1. Quit it, run 'threadlane hub uninstall' if its hub starts at login, delete $1 and run this again. Your projects stay in ~/.config/threadlane, and 'threadlane import' brings them over"; }
# This one answers with only a number.
if [ -e "$bin/threadlane" ]; then case "$("$bin/threadlane" --version 2>/dev/null)" in [0-9]*) ;; *) rust "$bin/threadlane" ;; esac; fi
if [ "$key" = macos_arm64 ]; then
  if [ "$(plutil -extract CFBundleIdentifier raw -o - "$apps/$name/Contents/Info.plist" 2>/dev/null)" = dev.threadlane.desktop ]; then rust "$apps/$name"; fi
  # The app moves to its new name, and what still runs from the old one would lose its program. Its hub is restarted below.
  busy() {
    running=$(ps -axo command=)
    printf '%s\n' "$running" | grep -F -e "$apps/$was/Contents/MacOS/threadlane" -e "$bin/threadlane-blood" | grep -qv -e ' --hub' -e ' --ssh-link '
  }
  quit="quit Threadlane and let its agents finish or stop them, then run this again"
  if [ -e "$apps/$was" ] && busy; then die "$quit"; fi
fi

mkdir -p "$into" "$bin"
# Beside the program, so that the last step is a rename on one disk.
tmp=$(mktemp -d "$into/.threadlane-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM

archive=Threadlane packed=$name program=threadlane
field() { sed -n "s/.*\"$1\": *\"\([^\"]*\)\".*/\1/p" "$tmp/release"; }
curl -fsSL -o "$tmp/release" "${THREADLANE_RELEASES:-$releases/latest/download}/threadlane-release.json" 2>/dev/null || {
  # Version 0.2.0 and earlier have only the old names.
  curl -fsSL -o "$tmp/release" "${THREADLANE_RELEASES:-$releases/latest/download}/threadlane-blood-update.json" || die "cannot find a release"
  archive=Threadlane-Blood packed=$was program=threadlane-blood
}
version=$(field version)
want=$(field "$key")
case "$version" in *[!0-9.]* | "") die "the release has no valid version" ;; esac
[ -n "$want" ] || die "version $version has no package for this machine"

echo "Downloading Threadlane $version..."
curl -fSL --progress-bar -o "$tmp/package" "${THREADLANE_RELEASES:-$releases/download/v$version}/$archive-$version-$file" || die "download failed"
if [ "$key" = macos_arm64 ]; then got=$(shasum -a 256 "$tmp/package"); else got=$(sha256sum "$tmp/package"); fi
[ "${got%% *}" = "$want" ] || die "the download does not match the release"

if [ "$key" != macos_arm64 ]; then
  tar -xzf "$tmp/package" -C "$tmp" "$program" "$program.png" || die "the download is damaged"
  if ! "$tmp/$program" --version >/dev/null 2>"$tmp/error"; then
    cat "$tmp/error" >&2
    die "this system lacks something the program needs. It needs glibc 2.38 or later, and on Debian or Ubuntu these packages: libwayland-client0 libxkbcommon0 libxcb1 libharfbuzz0b libfontconfig1 libfreetype6"
  fi
  # Other computers start it over SSH by this name, and updates replace it there.
  mv "$tmp/$program" "$bin/threadlane-blood"
  ln -sfn threadlane-blood "$bin/threadlane"
  # Path=/ makes the window open the project added last. Its window class is its title in lower case.
  share="${XDG_DATA_HOME:-$HOME/.local/share}"
  mkdir -p "$share/applications" "$share/icons/hicolor/256x256/apps"
  mv "$tmp/$program.png" "$share/icons/hicolor/256x256/apps/threadlane-blood.png"
  rm -f "$share/applications/threadlane-blood.desktop"
  cat > "$share/applications/threadlane.desktop" <<LAUNCHER
[Desktop Entry]
Type=Application
Name=Threadlane
Comment=Give coding agents tasks and review their work
Exec="$bin/threadlane"
Path=/
Icon=threadlane-blood
Categories=Development;
StartupWMClass=threadlane
LAUNCHER
  echo "Installed $bin/threadlane, and Threadlane in the application menu"
  [ -x /usr/bin/bwrap ] || echo "Claude and OpenCode also need the package bubblewrap here, which keeps them to their copy of a project."
  exit 0
fi

ditto -x -k "$tmp/package" "$tmp/new"
codesign --verify --strict "$tmp/new/$packed" || die "the app is damaged"
# In the space Main, because the one shown last can be on another computer.
if [ -e "$apps/$was" ]; then
  "$tmp/new/$packed/Contents/MacOS/threadlane" -s Main hub stop || die "Threadlane's hub does not stop. Run this again later"
  # The hub can have started an agent during the download. Its short helpers end by themselves.
  tries=0
  while busy; do
    tries=$((tries + 1))
    if [ "$tries" -gt 10 ]; then "$apps/$was/Contents/MacOS/threadlane" -s Main hub start || true; die "$quit"; fi
    sleep 1
  done
fi
if [ -e "$apps/$name" ]; then mv "$apps/$name" "$tmp/old"; fi
mv "$tmp/new/$packed" "$apps/$name" || { [ ! -e "$tmp/old" ] || mv "$tmp/old" "$apps/$name"; die "cannot install into $apps"; }
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane"
# Other computers start it over SSH by this name.
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane-blood"
if [ -e "$apps/$was" ]; then
  # The job that starts the hub at login knows the app by its path. The old app goes last, so that a second try does all of this again.
  if [ -e "$HOME/Library/LaunchAgents/dev.threadlane.blood.plist" ]; then "$bin/threadlane" -s Main hub login on; fi
  "$bin/threadlane" -s Main hub start
  rm -rf "${apps:?}/$was"
fi
echo "Installed $apps/$name and $bin/threadlane"
