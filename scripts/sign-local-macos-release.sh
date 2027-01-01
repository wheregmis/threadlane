#!/bin/sh
# Explicit, local-only staging of a signed release. Never replaces an installation.
# SIGN="Apple Development: ..." scripts/sign-local-macos-release.sh 0.2.8 /tmp/Threadlane-personal.app
set -eu
fail() { echo "sign-local-macos-release: $*" >&2; exit 1; }
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || fail "requires an Apple silicon Mac"
[ "$#" = 2 ] || fail "usage: SIGN=<existing Apple signing identity> $0 VERSION /absolute/output.app"
version=$1 out=$2 identity=${SIGN:-}
[ -n "$identity" ] && [ "$identity" != '-' ] || fail "choose an existing Apple Development or Developer ID Application signing identity using SIGN"
printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || fail "invalid release version"
case "$out" in /*.app) ;; *) fail "output must be an absolute .app path" ;; esac
[ ! -e "$out" ] && [ ! -L "$out" ] || fail "output exists; choose an unused staging path"
command -v minisign >/dev/null 2>&1 || fail "minisign is required to verify the project's release signature"
command -v python3 >/dev/null 2>&1 || fail "Python 3 is required for exclusive staging"
helper="$(CDPATH= cd "$(dirname "$0")" && pwd -P)/macos-exclusive-stage.py"
parent=$(CDPATH= cd "$(dirname "$out")" && pwd -P) || fail "output parent directory does not exist"
leaf=$(basename "$out")
out="$parent/$leaf"
parent_id=$(python3 "$helper" inspect-parent "$parent") || fail "choose an output folder owned by you and not writable by others"
[ ! -e "$out" ] && [ ! -L "$out" ] || fail "output exists; choose an unused staging path"
tmp=$(mktemp -d "$parent/.threadlane-sign.XXXXXX")
stage_id=$(python3 "$helper" inspect-parent "$tmp") || fail "cannot identify private staging directory"
cleanup() {
  # Never clean through a replaced parent or staging path.
  actual_parent=$(python3 "$helper" inspect-parent "$parent" 2>/dev/null || true)
  actual_stage=$(python3 "$helper" inspect-parent "$tmp" 2>/dev/null || true)
  if [ "$parent_id" = "$actual_parent" ] && [ "$stage_id" = "$actual_stage" ]; then
    rm -rf "$tmp"
  else
    echo "Staging directory identity changed; no cleanup was attempted." >&2
  fi
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP
base="https://github.com/wheregmis/threadlane/releases/download/v$version"
get() { /usr/bin/curl --fail --silent --show-error --location --proto '=https' --max-time 600 --max-filesize 200000000 --output "$2" "$base/$1"; }
get threadlane-release.json "$tmp/release.json"
get threadlane-release.json.sig "$tmp/release.sig"
/usr/bin/base64 -D -i "$tmp/release.sig" -o "$tmp/release.minisig" || fail "cannot decode the release signature"
# Same public key and outer base64 manifest signature as blood/updates.blood.
minisign -Vm "$tmp/release.json" -x "$tmp/release.minisig" -P 'RWSDk5EwwaixrUQu9MK9dROF9fgaROspv2Fa6HGOtxM9iSYk4uAed7wM' || fail "manifest signature did not verify"
[ "$(/usr/bin/plutil -extract version raw -o - "$tmp/release.json")" = "$version" ] || fail "signed manifest version does not match"
want=$(/usr/bin/plutil -extract macos_arm64 raw -o - "$tmp/release.json")
printf '%s\n' "$want" | grep -Eq '^[0-9a-f]{64}$' || fail "invalid signed archive checksum"
get "Threadlane-$version-macos-arm64.zip" "$tmp/package.zip"
got=$(/usr/bin/shasum -a 256 "$tmp/package.zip")
[ "${got%% *}" = "$want" ] || fail "archive does not match the signed release"
/usr/bin/ditto -x -k "$tmp/package.zip" "$tmp/unpack"
app="$tmp/unpack/Threadlane.app"
/usr/bin/codesign --verify --deep --strict "$app" || fail "release app signature refused"
[ "$(/usr/bin/plutil -extract CFBundleIdentifier raw -o - "$app/Contents/Info.plist")" = dev.threadlane.blood ] || fail "release has another bundle identifier"
[ "$(/usr/bin/plutil -extract CFBundleShortVersionString raw -o - "$app/Contents/Info.plist")" = "$version" ] || fail "release app version mismatch"
# The user explicitly selected their existing identity. The key stays in
# their keychain; this command may show the ordinary macOS permission prompt.
# Sign known nested executable first; never modify TCC, quarantine or trust stores.
/usr/bin/codesign --force --sign "$identity" "$app/Contents/MacOS/threadlane-phone-relay"
/usr/bin/codesign --force --sign "$identity" "$app"
/usr/bin/codesign --verify --deep --strict '-R=anchor apple generic and identifier "dev.threadlane.blood"' "$app" || fail "local signing did not verify against an Apple signing identity"
info=$(/usr/bin/codesign --display --verbose=2 "$app" 2>&1)
printf '%s\n' "$info" | grep -Eq '^Authority=(Apple Development|Developer ID Application):' || fail "use an existing Apple Development or Developer ID Application identity"
printf '%s\n' "$info" | grep -Eq '^TeamIdentifier=[A-Z0-9]{10}$' || fail "signature has no stable Apple team identifier"
# When an existing installation is supplied explicitly, prove continuity
# before making the staged app available. Never replace or alter CURRENT.
if [ -n "${CURRENT:-}" ]; then
  /usr/bin/codesign --verify --deep --strict "$CURRENT" || fail "cannot verify the current app"
  [ "$(/usr/bin/plutil -extract CFBundleIdentifier raw -o - "$CURRENT/Contents/Info.plist")" = dev.threadlane.blood ] || fail "current app has another bundle identifier"
  previous=$(/usr/bin/codesign --display --verbose=2 "$CURRENT" 2>&1) || fail "cannot inspect current signature"
  [ "$(printf '%s\n' "$previous" | sed -n 's/^Identifier=//p')" = dev.threadlane.blood ] || fail "current signed identifier differs"
  if printf '%s\n' "$previous" | grep -qx 'Signature=adhoc'; then
    echo "The current app is ad-hoc signed. Switching to certificate signing may require one fresh macOS approval." >&2
  else
    /usr/bin/codesign --verify --strict '-R=anchor apple generic and identifier "dev.threadlane.blood"' "$CURRENT" >/dev/null 2>&1 || fail "cannot verify the current Apple signing identity"
    team=$(printf '%s\n' "$info" | sed -n 's/^TeamIdentifier=//p')
    previous_team=$(printf '%s\n' "$previous" | sed -n 's/^TeamIdentifier=//p')
    [ "$previous_team" = "$team" ] || fail "different Apple signing team; current installation unchanged"
    previous_requirements=$(/usr/bin/codesign --display -r- "$CURRENT" 2>&1) || fail "cannot read current designated requirement"
    new_requirements=$(/usr/bin/codesign --display -r- "$app" 2>&1) || fail "cannot read staged designated requirement"
    previous_req=$(printf '%s\n' "$previous_requirements" | sed -n 's/^designated => //p')
    new_req=$(printf '%s\n' "$new_requirements" | sed -n 's/^designated => //p')
    [ -n "$previous_req" ] && [ -n "$new_req" ] || fail "designated requirements unavailable"
    /usr/bin/codesign --verify --strict "-R=$previous_req" "$app" >/dev/null 2>&1 || fail "staged app does not satisfy the current app requirement"
    /usr/bin/codesign --verify --strict "-R=$new_req" "$CURRENT" >/dev/null 2>&1 || fail "current app does not satisfy the staged app requirement"
  fi
fi
# The fully verified app already lives in a private sibling directory. Publish
# by native exclusive rename using checked directory descriptors; never copy
# through the caller's target path or overwrite an existing output.
app_id=$(/usr/bin/stat -f '%d:%i' "$app") || fail "cannot identify verified staged app"
python3 "$helper" publish "$parent" "$parent_id" "$tmp" "$stage_id" "$app_id" "$leaf" || fail "cannot publish staged app without replacing another path"
echo "Staged locally signed Threadlane $version at $out. No app was installed. Keep the same identity for future releases; inspect the designated requirements before replacing an existing signed app."
