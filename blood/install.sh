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
numeric_version() {
  case "$1" in ""|.*|*.|*..*|*[!0-9.]*) return 1 ;; esac
  case "$1" in *.*.*.*) return 1 ;; esac
  case "$1" in [0-9]*.[0-9]*.[0-9]*) return 0 ;; esac
  return 1
}
legacy_rust_version() {
  case "$1" in "threadlane 0.1."*) ;; *) return 1 ;; esac
  patch=${1#"threadlane 0.1."}
  case "$patch" in ""|*[!0-9]*|0?*) return 1 ;; esac
  case "$patch" in [0-9]|[0-9][0-9]) ;; *) return 1 ;; esac
  [ "$patch" -le 84 ]
}
# This one answers with only a number. Probe first, and only give migration
# instructions for a successful, exact match to the old clap output family.
existing="$bin/threadlane"
if [ -L "$existing" ] && [ ! -e "$existing" ]; then
  die "the existing $existing is a symbolic link that does not resolve; it was left unchanged and nothing was downloaded or installed. Inspect it with: ls -l $existing"
fi
if [ -e "$existing" ]; then
  if out=$("$existing" --version); then status=0; else status=$?; fi
  if [ "$status" -ne 0 ]; then
    die "could not probe the existing $existing: --version failed with exit status $status; it was left unchanged and nothing was downloaded or installed. Inspect it with: ls -l $existing; $existing --version"
  elif numeric_version "$out"; then
    :
  elif legacy_rust_version "$out"; then
    rust "$existing"
  elif [ -z "$out" ]; then
    die "could not probe the existing $existing: --version succeeded but printed no version; it was left unchanged and nothing was downloaded or installed. Inspect it with: ls -l $existing; $existing --version"
  else
    die "could not identify the existing $existing: --version succeeded but printed an unrecognized version; it was left unchanged and nothing was downloaded or installed. Inspect it with: ls -l $existing; $existing --version"
  fi
fi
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
installed=no
cleanup() {
  # If the old app was moved aside, it is the only known-good copy until
  # installation completes. Never let an EXIT/signal trap delete it.
  backup="$tmp/old/$name"
  if [ "$installed" = no ] && [ -e "$backup" ]; then
    if [ ! -e "$apps/$name" ] && [ ! -L "$apps/$name" ]; then
      mv -n "$backup" "$apps/" || true
    fi
    if [ -e "$backup" ]; then
      echo "install.sh: the previous app is preserved at $backup; inspect it before retrying." >&2
      return
    fi
  fi
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP

command -v minisign >/dev/null 2>&1 || die "minisign is required to verify the project's release signature"
update_key='RWSDk5EwwaixrUQu9MK9dROF9fgaROspv2Fa6HGOtxM9iSYk4uAed7wM'
archive=Threadlane packed=$name program=threadlane manifest=threadlane-release.json
field() { sed -n "s/.*\"$1\": *\"\([^\"]*\)\".*/\1/p" "$tmp/release"; }
curl -fsSL -o "$tmp/release" "${THREADLANE_RELEASES:-$releases/latest/download}/threadlane-release.json" 2>/dev/null || {
  # Version 0.2.0 and earlier have only the old names.
  curl -fsSL -o "$tmp/release" "${THREADLANE_RELEASES:-$releases/latest/download}/threadlane-blood-update.json" || die "cannot find a release"
  archive=Threadlane-Blood packed=$was program=threadlane-blood manifest=threadlane-blood-update.json
}
# The legacy filename is supported only with its own valid detached signature.
# A present but invalid new manifest never falls back to an older channel.
curl -fsSL -o "$tmp/release.sig" "${THREADLANE_RELEASES:-$releases/latest/download}/$manifest.sig" || die "cannot find the release signature"
if [ "$key" = macos_arm64 ]; then
  /usr/bin/base64 -D -i "$tmp/release.sig" -o "$tmp/release.minisig" || die "cannot decode the release signature"
else
  base64 -d "$tmp/release.sig" > "$tmp/release.minisig" || die "cannot decode the release signature"
fi
minisign -Vm "$tmp/release" -x "$tmp/release.minisig" -P "$update_key" || die "the release signature is invalid; nothing was installed"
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
# A cryptographically valid signature can still describe a different app to
# macOS. Never silently replace an identity-signed installation with ad hoc or
# mismatched code. Ad hoc is deliberately retained for the existing release channel.
check_app_identity() {
  path=$1
  [ -d "$path" ] && [ ! -L "$path" ] || die "app path is not a regular bundle directory; nothing was installed"
  /usr/bin/codesign --verify --deep --strict "$path" || die "cannot verify the app signature; nothing was installed"
  bundle=$(/usr/bin/plutil -extract CFBundleIdentifier raw -o - "$path/Contents/Info.plist") || die "cannot read the app bundle identifier"
  [ "$bundle" = dev.threadlane.blood ] || die "the app has a different bundle identifier; nothing was installed"
  info=$(/usr/bin/codesign --display --verbose=2 "$path" 2>&1) || die "cannot inspect the app signature"
  identifier=$(printf '%s\n' "$info" | sed -n 's/^Identifier=//p')
  [ "$identifier" = "$bundle" ] || die "the signed identifier does not match the bundle"
  team=$(printf '%s\n' "$info" | sed -n 's/^TeamIdentifier=//p')
  [ -n "$team" ] || die "cannot identify the signing team"
  if printf '%s\n' "$info" | grep -qx 'Signature=adhoc'; then adhoc=yes; requirement=""
  else
    printf '%s\n' "$info" | grep -q '^Signature size=' || die "cannot identify the code signature"
    adhoc=no
    printf '%s\n' "$team" | grep -Eq '^[A-Z0-9]{10}$' || die "the app has no stable Apple signing team; nothing was installed"
    /usr/bin/codesign --verify --strict '-R=anchor apple generic and identifier "dev.threadlane.blood"' "$path" >/dev/null 2>&1 || die "cannot verify the Apple signing identity; nothing was installed"
    requirements=$(/usr/bin/codesign --display -r- "$path" 2>&1) || die "cannot read the designated requirement"
    requirement=$(printf '%s\n' "$requirements" | sed -n 's/^designated => //p')
    [ -n "$requirement" ] || die "cannot read the designated requirement"
  fi
}
new="$tmp/new/$packed"
check_app_identity "$new"
new_adhoc=$adhoc new_team=$team new_requirement=$requirement
if [ -e "$apps/$name" ] && [ -e "$apps/$was" ]; then
  die "both Threadlane app names exist; inspect and choose which installation to keep before updating"
fi
old="$apps/$name"
[ -e "$old" ] || old="$apps/$was"
if [ -e "$old" ]; then
  check_app_identity "$old"
  if [ "$adhoc" = no ]; then
    mismatch="the update has a different macOS signing identity; your current app was kept. Install a release signed with the same identity, or explicitly choose a new signing channel"
    [ "$new_adhoc" = no ] && [ "$team" = "$new_team" ] || die "$mismatch"
    /usr/bin/codesign --verify --strict "-R=$requirement" "$new" >/dev/null 2>&1 || die "$mismatch"
    /usr/bin/codesign --verify --strict "-R=$new_requirement" "$old" >/dev/null 2>&1 || die "$mismatch"
  else
    echo "Warning: the existing app is ad-hoc signed; macOS permissions may need approval again after this update." >&2
  fi
elif [ "$new_adhoc" = yes ]; then
  echo "Warning: this app is ad-hoc signed; macOS permissions may need approval again after future updates." >&2
fi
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
# Rename within the private stage first, then move into the parent directory.
# This keeps the basename fixed and -n refuses a concurrently recreated app.
mkdir "$tmp/staged" "$tmp/old"
mv "$tmp/new/$packed" "$tmp/staged/$name" || die "cannot stage the app"
if [ -e "$apps/$name" ]; then mv "$apps/$name" "$tmp/old/" || die "cannot preserve the current app"; fi
mv -n "$tmp/staged/$name" "$apps/" || die "cannot install into $apps"
[ ! -e "$tmp/staged/$name" ] || die "another app appeared at the destination; the old app was preserved"
/usr/bin/codesign --verify --deep --strict "$apps/$name" || die "installed app signature verification failed"
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane"
# Other computers start it over SSH by this name.
ln -sfn "$apps/$name/Contents/MacOS/threadlane" "$bin/threadlane-blood"
if [ -e "$apps/$was" ]; then
  # The job that starts the hub at login knows the app by its path. The old app goes last, so that a second try does all of this again.
  if [ -e "$HOME/Library/LaunchAgents/dev.threadlane.blood.plist" ]; then "$bin/threadlane" -s Main hub login on; fi
  "$bin/threadlane" -s Main hub start
  rm -rf "${apps:?}/$was"
fi
installed=yes
echo "Installed $apps/$name and $bin/threadlane"
