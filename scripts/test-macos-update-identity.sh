#!/bin/sh
# Real ad-hoc app signatures in a disposable HOME, with a local fake release.
set -eu
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || exit 0
cd "$(dirname "$0")/.."
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
export HOME="$root/home"
export THREADLANE_APP_DIR="$root/apps" THREADLANE_BIN_DIR="$root/bin" THREADLANE_RELEASES="file://$root/release"
mkdir -p "$HOME" "$THREADLANE_APP_DIR" "$THREADLANE_BIN_DIR" "$root/release" "$root/build"
fail() { echo "test-macos-update-identity: $*" >&2; exit 1; }
. scripts/fixture-release-signing.sh
fixture_signer "$root"
make_app() {
  app=$1 id=$2 version=$3
  mkdir -p "$app/Contents/MacOS"
  cp /usr/bin/true "$app/Contents/MacOS/threadlane"
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>$id</string><key>CFBundleExecutable</key><string>threadlane</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleVersion</key><string>$version</string></dict></plist>
PLIST
  /usr/bin/codesign --force --sign - "$app"
}
pack() {
  /usr/bin/ditto -c -k --keepParent "$root/build/Threadlane.app" "$root/release/Threadlane-9.9.9-macos-arm64.zip"
  sum=$(/usr/bin/shasum -a 256 "$root/release/Threadlane-9.9.9-macos-arm64.zip")
  printf '{"version": "9.9.9", "macos_arm64": "%s", "linux_x86_64": "", "linux_arm64": ""}\n' "${sum%% *}" > "$root/release/threadlane-release.json"
  fixture_sign_manifest "$root/release/threadlane-release.json"
}
old="$THREADLANE_APP_DIR/Threadlane.app"
make_app "$old" dev.threadlane.blood 1
old_hash=$(/usr/bin/shasum -a 256 "$old/Contents/Info.plist")
make_app "$root/build/Threadlane.app" dev.other.app 2
pack
# Reject a missing or tampered signature even with an otherwise valid archive.
mv "$root/release/threadlane-release.json.sig" "$root/valid.sig"
if sh "$fixture_install" >"$root/said" 2>&1; then fail "installer accepted a missing signature"; fi
grep -q 'cannot find the release signature' "$root/said"
mv "$root/valid.sig" "$root/release/threadlane-release.json.sig"
printf ' ' >> "$root/release/threadlane-release.json"
if sh "$fixture_install" >"$root/said" 2>&1; then fail "installer accepted a tampered manifest"; fi
grep -q 'release signature is invalid' "$root/said"
[ "$(/usr/bin/shasum -a 256 "$old/Contents/Info.plist")" = "$old_hash" ]
rm -f "$root/release/Threadlane-9.9.9-macos-arm64.zip"
pack
if sh "$fixture_install" >"$root/said" 2>&1; then echo "installer accepted another bundle identifier" >&2; exit 1; fi
grep -q 'different bundle identifier' "$root/said"
[ "$(/usr/bin/shasum -a 256 "$old/Contents/Info.plist")" = "$old_hash" ]
[ ! -e "$THREADLANE_BIN_DIR/threadlane" ]
# Same bundle ID ad-hoc builds remain updateable, with an explicit permission warning.
rm -rf "$root/build/Threadlane.app" "$root/release/Threadlane-9.9.9-macos-arm64.zip"
make_app "$root/build/Threadlane.app" dev.threadlane.blood 2
pack
# Deterministic interruption at the exact backup-to-new-app boundary. Only
# the isolated installer copy is fault-injected, never production source.
interrupted="$root/interrupted-install.sh"
sed 's|^mv -n "$tmp/staged/$name" "$apps/" .*|kill -TERM $$|' "$fixture_install" > "$interrupted"
grep -Fqx 'kill -TERM $$' "$interrupted" || fail "interrupt injection point missing"
if sh "$interrupted" >"$root/said" 2>&1; then fail "interrupted installer unexpectedly succeeded"; fi
[ "$(/usr/bin/shasum -a 256 "$old/Contents/Info.plist")" = "$old_hash" ] || fail "old app was not restored after interrupt"
[ ! -e "$THREADLANE_BIN_DIR/threadlane" ] || fail "interrupted install changed command link"
# If another app directory appears after backup, do not overwrite it or
# delete the original. Retain the old bundle for explicit recovery.
raced="$root/raced-install.sh"
sed 's|^mv -n "$tmp/staged/$name" "$apps/" .*|mkdir "$apps/$name"; : > "$apps/$name/raced"; exit 1|' "$fixture_install" > "$raced"
grep -Fq ': > "$apps/$name/raced"' "$raced" || fail "race injection point missing"
if sh "$raced" >"$root/said" 2>&1; then fail "raced installer unexpectedly succeeded"; fi
[ -f "$old/raced" ] || fail "installer touched the raced directory"
backup=$(find "$THREADLANE_APP_DIR" -path '*/old/Threadlane.app' -type d)
[ -d "$backup" ] || fail "old app backup was deleted"
[ "$(/usr/bin/shasum -a 256 "$backup/Contents/Info.plist" | cut -d' ' -f1)" = "${old_hash%% *}" ] || fail "retained backup changed"
rm -rf "$old"
mv "$backup" "$THREADLANE_APP_DIR/"
sh "$fixture_install" >"$root/said" 2>&1
grep -q 'ad-hoc signed' "$root/said"
[ "$(/usr/bin/plutil -extract CFBundleVersion raw -o - "$old/Contents/Info.plist")" = 2 ]
/usr/bin/codesign --verify --deep --strict "$old"
[ -L "$THREADLANE_BIN_DIR/threadlane" ]
# Native exclusive output staging for the personal-signing helper. Use the
# already-signed synthetic app, not any personal signing certificate.
helper=scripts/macos-exclusive-stage.py
mkdir -m 700 "$root/publish"
parent=$(CDPATH= cd "$root/publish" && pwd -P)
stage="$parent/.stage"
mkdir -m 700 "$stage" "$stage/unpack"
/usr/bin/ditto "$old" "$stage/unpack/Threadlane.app"
parent_id=$(python3 "$helper" inspect-parent "$parent")
stage_id=$(python3 "$helper" inspect-parent "$stage")
app_id=$(/usr/bin/stat -f '%d:%i' "$stage/unpack/Threadlane.app")
mkdir "$parent/Result.app"
: > "$parent/Result.app/sentinel"
if python3 "$helper" publish "$parent" "$parent_id" "$stage" "$stage_id" "$app_id" Result.app; then fail "exclusive rename overwrote or nested in existing directory"; fi
[ -f "$parent/Result.app/sentinel" ] && [ -d "$stage/unpack/Threadlane.app" ] || fail "existing directory was touched"
rm -rf "$parent/Result.app"
ln -s "$old" "$parent/Result.app"
if python3 "$helper" publish "$parent" "$parent_id" "$stage" "$stage_id" "$app_id" Result.app; then fail "exclusive rename replaced a symlink"; fi
[ -L "$parent/Result.app" ] && [ -d "$stage/unpack/Threadlane.app" ] || fail "existing symlink was touched"
rm "$parent/Result.app"
# A parent swapped after the script selected it cannot receive the bundle.
mv "$parent" "$root/prior-parent"
mkdir -m 700 "$parent"
: > "$parent/sentinel"
if python3 "$helper" publish "$parent" "$parent_id" "$stage" "$stage_id" "$app_id" Result.app; then fail "exclusive rename used a replaced parent"; fi
[ -f "$parent/sentinel" ] && [ -d "$root/prior-parent/.stage/unpack/Threadlane.app" ] || fail "parent race touched another directory"
rm -rf "$parent"
mv "$root/prior-parent" "$parent"
python3 "$helper" publish "$parent" "$parent_id" "$stage" "$stage_id" "$app_id" Result.app
[ ! -e "$stage/unpack/Threadlane.app" ] && [ -d "$parent/Result.app" ] || fail "exclusive stage did not publish"
/usr/bin/codesign --verify --deep --strict "$parent/Result.app"
echo "macOS installer and exclusive staging identity guards passed."
