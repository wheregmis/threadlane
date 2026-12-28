#!/bin/sh
# Install or update Threadlane from a GitHub release.
#   curl -fsSL https://raw.githubusercontent.com/wheregmis/threadlane/main/old/install.sh | sh
#   curl -fsSL .../install.sh | sh -s -- 0.1.55      # a specific version
# Env: THREADLANE_BIN_DIR (default ~/.local/bin), THREADLANE_APP_DIR (macOS, default ~/Applications).
# On macOS the bin folder is listed in ~/Library/Application Support/Threadlane/cli-dirs for the app.
# Only program files are replaced; hub data and client config are never touched.
set -eu

REPO=wheregmis/threadlane
BIN_DIR=${THREADLANE_BIN_DIR:-$HOME/.local/bin}
APP_DIR=${THREADLANE_APP_DIR:-$HOME/Applications}

die() { echo "install.sh: $*" >&2; exit 1; }

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) platform=macos-arm64; ext=zip ;;
  Linux-x86_64) platform=linux-x86_64; ext=tar.gz ;;
  Linux-aarch64 | Linux-arm64) platform=linux-aarch64; ext=tar.gz ;;
  *) die "unsupported platform $(uname -s) $(uname -m); releases cover macOS arm64, Linux x86_64 and Linux aarch64" ;;
esac

command -v curl >/dev/null 2>&1 || die "curl is required"
if [ "$ext" = zip ]; then command -v unzip >/dev/null 2>&1 || die "unzip is required"
else command -v tar >/dev/null 2>&1 || die "tar is required"; fi

if [ $# -gt 0 ]; then
  version=${1#v}
else
  tag=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest") \
    || die "could not look up the latest release"
  version=${tag##*/v}
fi
case "$version" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) die "bad version '$version'; expected something like 0.1.56" ;;
esac

asset="Threadlane-$version-$platform.$ext"
base="https://github.com/$REPO/releases/download/v$version"
tmp=$(mktemp -d) || die "cannot make a temporary directory"
trap 'rm -rf "$tmp"' EXIT INT TERM

echo "Downloading Threadlane $version for $platform..."
curl -fSL --progress-bar -o "$tmp/$asset" "$base/$asset" || die "download failed: $base/$asset"

if curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"; then
  want=$(awk -v f="$asset" '$2 == f { print $1 }' "$tmp/SHA256SUMS")
  [ -n "$want" ] || die "SHA256SUMS has no entry for $asset"
  if command -v sha256sum >/dev/null 2>&1; then got=$(sha256sum "$tmp/$asset" | awk '{ print $1 }')
  elif command -v shasum >/dev/null 2>&1; then got=$(shasum -a 256 "$tmp/$asset" | awk '{ print $1 }')
  else die "sha256sum or shasum is required to verify the download"; fi
  [ "$got" = "$want" ] || die "checksum mismatch for $asset"
  echo "Checksum verified."
else
  die "release v$version has no SHA256SUMS; refusing to install unverified files"
fi

mkdir -p "$tmp/x"
if [ "$ext" = zip ]; then unzip -q "$tmp/$asset" -d "$tmp/x"; else tar -xzf "$tmp/$asset" -C "$tmp/x"; fi

mkdir -p "$BIN_DIR"
# hold FD FILE: takes an exclusive flock on FILE through fd FD, held until
# this script exits, waiting for whoever holds it.
hold() {
  eval "exec $1>>\"\$2\"" || die "cannot open $2"
  if command -v flock >/dev/null 2>&1; then flock "$1" || die "cannot lock $2"
  elif command -v perl >/dev/null 2>&1; then
    perl -MFcntl=:flock -e 'open(my $f, ">&=", $ARGV[0]) or die $!; flock($f, LOCK_EX) or die $!' "$1" \
      || die "cannot lock $2"
  else die "flock or perl is required to lock $2"; fi
}
# Takes the lock the app holds while it updates this folder's CLI, so the
# app never acts on a CLI and record this script is between writing.
if [ -f "$tmp/x/threadlane" ]; then hold 9 "$BIN_DIR/.threadlane.lock"; fi
# The macOS app, started from Finder or the Dock, cannot see
# THREADLANE_BIN_DIR, so list this folder where it looks for CLIs to keep on
# its build. Listed before any file here is replaced, so a CLI this script
# replaces stays where the app looks even if a later step fails. A listed CLI
# is still updated only while the record below names it.
if [ "$platform" = macos-arm64 ] && [ -f "$tmp/x/threadlane" ]; then
  dirs="$HOME/Library/Application Support/Threadlane/cli-dirs"
  bin_abs=$(cd "$BIN_DIR" && pwd -P) || die "cannot resolve $BIN_DIR"
  nl='
'
  case "$bin_abs" in
    *"$nl"*) die "cannot list $BIN_DIR for the app: its path has a line break" ;;
    /*) ;;
    *) die "cannot resolve $BIN_DIR" ;;
  esac
  mkdir -p "${dirs%/*}" || die "cannot list $BIN_DIR for the app"
  # Installs into other bin folders share this list: one at a time reads,
  # extends and replaces it, each from its own staging file.
  hold 8 "$dirs.lock"
  if [ ! -e "$dirs" ] || ! grep -Fxq -- "$bin_abs" "$dirs"; then
    new=$(mktemp "$dirs.XXXXXX") || die "cannot list $BIN_DIR for the app"
    { { [ ! -e "$dirs" ] || cat "$dirs"; } > "$new" && printf '%s\n' "$bin_abs" >> "$new" \
        && chmod 644 "$new" && mv -f "$new" "$dirs"; } \
      || { rm -f "$new"; die "cannot list $BIN_DIR for the app"; }
  fi
fi

# Records the CLI written here, so the app's updates may bring it to the app's
# build: `<sha256> <version> <device>:<inode>`. The hash is of the verified
# release's file, never of what sits in $BIN_DIR now, and the identity is of
# the file this script staged: a CLI changed or replaced since (built, linked
# or installed another way, even as a byte-identical copy) does not match, and
# the app leaves that CLI alone.
record="$BIN_DIR/.threadlane.sha256"
# write_record LINES...: replaces the record in one rename.
write_record() {
  { printf '%s\n' "$@" > "$record.new" && mv -f "$record.new" "$record"; } \
    || { rm -f "$record.new"; die "cannot record $BIN_DIR/threadlane"; }
}
if [ -f "$tmp/x/threadlane" ]; then
  if command -v sha256sum >/dev/null 2>&1; then sum=$(sha256sum "$tmp/x/threadlane" | awk '{ print $1 }')
  else sum=$(shasum -a 256 "$tmp/x/threadlane" | awk '{ print $1 }'); fi
  [ -n "$sum" ] || die "cannot hash the release's threadlane"
fi
# Move into place with a rename so a running hub keeps its old inode until restarted.
for f in threadlane threadlane-hub threadlane-desktop; do
  [ -f "$tmp/x/$f" ] || continue
  # Any failed step stops the install, so the record never names a file this
  # script did not write.
  { cp "$tmp/x/$f" "$BIN_DIR/.$f.new" && chmod 755 "$BIN_DIR/.$f.new"; } \
    || { rm -f "$BIN_DIR/.$f.new"; die "cannot install $BIN_DIR/$f"; }
  if [ "$f" = threadlane ]; then
    # Which file this script wrote (device:inode, kept by the rename), so a
    # byte-identical copy another tool puts there later is not taken as ours.
    cli_id=$(stat -c '%d:%i' "$BIN_DIR/.$f.new" 2>/dev/null || stat -f '%d:%i' "$BIN_DIR/.$f.new" 2>/dev/null) || cli_id=
    case "$cli_id" in
      *[0-9]:[0-9]*) ;;
      *) rm -f "$BIN_DIR/.$f.new"; die "cannot identify $BIN_DIR/.$f.new" ;;
    esac
    # Before the rename, the record names both the CLI in place (its earlier
    # lines) and the staged one, so whichever is in place if a later step
    # fails, the app still knows it as ours.
    earlier=
    if [ -e "$record" ]; then
      earlier=$(cat "$record") || { rm -f "$BIN_DIR/.$f.new"; die "cannot read $record"; }
    fi
    if [ -n "$earlier" ]; then write_record "$earlier" "$sum $version $cli_id"
    else write_record "$sum $version $cli_id"; fi
  fi
  mv -f "$BIN_DIR/.$f.new" "$BIN_DIR/$f" || { rm -f "$BIN_DIR/.$f.new"; die "cannot install $BIN_DIR/$f"; }
  echo "Installed $BIN_DIR/$f"
done
# Only the CLI in place now.
if [ -f "$tmp/x/threadlane" ]; then write_record "$sum $version $cli_id"; fi

if [ -d "$tmp/x/Threadlane.app" ]; then
  mkdir -p "$APP_DIR"
  rm -rf "$APP_DIR/Threadlane.app"
  cp -R "$tmp/x/Threadlane.app" "$APP_DIR/Threadlane.app"
  echo "Installed $APP_DIR/Threadlane.app"
fi

echo "Threadlane $version installed."
if "$BIN_DIR/threadlane" hub status >/dev/null 2>&1; then
  echo "Restart Threadlane with: threadlane hub stop && threadlane hub start"
else
  echo "Restart a running hub or app to use it."
fi
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Add $BIN_DIR to your PATH to run threadlane." ;;
esac
