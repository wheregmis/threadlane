#!/bin/sh
# Stamp the binary, not a mutable sidecar, with the exact clean commit or source-tree fingerprint.
set -eu
cd "$(dirname "$0")/.."
stamp=blood/build_stamp.blood
lock=blood/.worker-build-stamp.lock
mkdir "$lock" || { echo 'Another Threadlane build is stamping this checkout.' >&2; exit 1; }
cp "$stamp" "$lock/original" || { rmdir "$lock"; exit 1; }
trap 'mv "$lock/original" "$stamp"; rm -f "$lock/stamped"; rmdir "$lock"' EXIT
trap 'exit 1' HUP INT TERM
id=
if git rev-parse --verify HEAD >/dev/null 2>&1; then
  if state=$(git status --porcelain --untracked-files=normal) && [ -z "$state" ]; then
    id=$(git rev-parse HEAD)
  else
    # Include every tracked or unignored source file and its content (not the path of the checkout).
    # Unusual filenames which cannot be enumerated here fail closed, rather than masquerade as a clean commit.
    if files=$(git ls-files --cached --others --exclude-standard -- blood pkg workspace.blood package.lock Makefile scripts/build-blood.sh) && tree=$(printf '%s\n' "$files" | LC_ALL=C sort -u | while IFS= read -r path; do
      if [ "$path" = blood/build_stamp.blood ]; then continue; fi
      if [ -f "$path" ]; then digest=$(openssl dgst -sha256 -r "$path") || exit 1; blob=${digest%% *}; [ "${#blob}" -eq 64 ] || exit 1; printf '%s %s\n' "$blob" "$path"; elif [ ! -e "$path" ] && ! printf '%s' "$path" | grep -q '^"'; then printf 'missing %s\n' "$path"; else exit 1; fi
    done); then
      digest=$(printf '%s\n' "$tree" | openssl dgst -sha256 -r)
      id="tree-${digest%% *}"
    fi
  fi
fi
case "$id" in
  "") ;;
  tree-*) value=${id#tree-}; [ "${#value}" -eq 64 ] || exit 1; case "$value" in *[!0-9a-f]*) exit 1 ;; esac ;;
  *) [ "${#id}" -eq 40 ] || exit 1; case "$id" in *[!0-9a-f]*) exit 1 ;; esac ;;
esac
printf 'namespace threadlane\n\nconst WORKER_BUILD: str = "%s"\n' "$id" > "$lock/stamped"
mv "$lock/stamped" "$stamp"
(cd blood && blood build threadlane.main -o threadlane)
# How the Mac app reaches iPhones, see blood/phonelink.blood.
if [ "$(uname -s)" = Darwin ]; then
  xcrun swiftc -swift-version 5 -O -parse-as-library -target "$(uname -m)-apple-macos15.0" ios/Relay.swift relay-client/mac.swift -o blood/threadlane-phone-relay
fi
