#!/bin/sh
# A compatible raw worker artifact, produced without signing keys. The app verifies the exact build and hash.
# For a dirty development tree, build the same source tree on the target platform first: make build.
# Select this directory on the hub via THREADLANE_WORKER_ARTIFACTS. Do not edit or reuse an old .sha256.
set -eu
cd "$(dirname "$0")/.."
out=${1:?output directory required}
case "$(uname -s)-$(uname -m)" in
 Darwin-arm64) platform=macos-arm64 ;;
 Linux-x86_64) platform=linux-x86_64 ;;
 Linux-aarch64) platform=linux-arm64 ;;
 *) echo 'Unsupported worker target' >&2; exit 1 ;;
esac
mkdir -p "$out"
file="$out/threadlane-$platform"
install -m 755 blood/threadlane "$file"
if [ "$platform" = macos-arm64 ]; then codesign --force --sign - "$file"; fi
digest=$(openssl dgst -sha256 -r "$file")
printf '%s\n' "${digest%% *}" > "$file.sha256"
info=$("$file" --worker-build)
if [ -n "${GITHUB_SHA:-}" ]; then
  printf '%s\n' "$info" | grep -F "\"build\":\"$(git rev-parse HEAD)\"" >/dev/null || { echo 'CI worker does not identify its exact checkout.' >&2; exit 1; }
fi
printf '%s\n' "$info"
