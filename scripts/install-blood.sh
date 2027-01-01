#!/bin/sh
# Tests blood/install.sh in a home folder of its own, with the archives of this machine that pack-blood.sh made.
#   scripts/install-blood.sh PACKAGE_DIR
set -eu
cd "$(dirname "$0")/.."
from=$(cd "$1" && pwd)
root=$(mktemp -d)
export HOME="$root/home" XDG_DATA_HOME="$root/home/share" THREADLANE_RELEASES="file://$root/release"
unset THREADLANE_BLOOD_HOME THREADLANE_SPACES THREADLANE_BIN_DIR THREADLANE_APP_DIR
bin="$HOME/.local/bin"
apps="$HOME/Applications"
trap '"$bin/threadlane" hub stop >/dev/null 2>&1 || true; rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$bin" "$root/release"
fail() { echo "install-blood.sh: $*" >&2; exit 1; }
. scripts/fixture-release-signing.sh
fixture_signer "$root"
sum() { openssl dgst -sha256 -r "$from/$1"-[0-9]*-* | cut -d' ' -f1; }
manifest() {
  s=$(sum "$1")
  printf '{"version": "%s", "macos_arm64": "%s", "linux_x86_64": "%s", "linux_arm64": "%s"}\n' "$version" "$s" "$s" "$s" > "$root/release/$2"
  fixture_sign_manifest "$root/release/$2"
}
version=$(blood/threadlane --version)

# The Rust app's command is not replaced.
printf '#!/bin/sh\necho threadlane 0.1.84\n' > "$bin/threadlane"
chmod +x "$bin/threadlane"
if sh "$fixture_install" 2>"$root/said"; then fail "replaced the Rust app's command"; fi
grep -q "Rust version" "$root/said" || fail "did not name the Rust app"
rm "$bin/threadlane"

# A release from before the new name.
cp "$from"/Threadlane-Blood-* "$root/release/"
manifest Threadlane-Blood threadlane-blood-update.json
sh "$fixture_install"
[ "$("$bin/threadlane" --version)" = "$version" ] || fail "an old release does not install"

# Back to what version 0.2.0 left behind, with a hub that runs.
rm "$bin/threadlane"
if [ "$(uname -s)" = Darwin ]; then
  mv "$apps/Threadlane.app" "$apps/Threadlane Blood.app"
  ln -sfn "$apps/Threadlane Blood.app/Contents/MacOS/threadlane" "$bin/threadlane-blood"
  "$apps/Threadlane Blood.app/Contents/MacOS/threadlane" hub login on
  "$apps/Threadlane Blood.app/Contents/MacOS/threadlane" hub start
else
  mv "$XDG_DATA_HOME/applications/threadlane.desktop" "$XDG_DATA_HOME/applications/threadlane-blood.desktop"
fi
"$bin/threadlane-blood" -C "$PWD" add "Stays on the board"

cp "$from"/Threadlane-[0-9]* "$root/release/"
manifest Threadlane threadlane-release.json
sh "$fixture_install"
for command in threadlane threadlane-blood; do [ "$("$bin/$command" --version)" = "$version" ] || fail "$command does not start"; done
"$bin/threadlane" -C "$PWD" tasks | grep "Stays on the board"
if [ "$(uname -s)" = Darwin ]; then
  [ ! -e "$apps/Threadlane Blood.app" ] || fail "the old app is still there"
  [ "$(plutil -extract CFBundleName raw -o - "$apps/Threadlane.app/Contents/Info.plist")" = Threadlane ] || fail "the app has another name"
  # shellcheck disable=SC2009
  ps -axo command= | grep -F "$apps/Threadlane.app/Contents/MacOS/threadlane --hub" | grep -qv grep || fail "the hub does not run from the new app"
  grep -qF "$apps/Threadlane.app/Contents/MacOS/threadlane" "$HOME/Library/LaunchAgents/dev.threadlane.blood.plist" || fail "the login job does not start the new app"
else
  grep -q '^Name=Threadlane$' "$XDG_DATA_HOME/applications/threadlane.desktop" || fail "the launcher has another name"
  [ ! -e "$XDG_DATA_HOME/applications/threadlane-blood.desktop" ] || fail "the old launcher is still there"
fi
echo "The installer works."
