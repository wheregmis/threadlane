#!/bin/sh
# Installs a pinned Forge release (https://github.com/0xtlt/forge) and puts
# it on PATH. If the install fails, it warns and exits 0: scripts/forge.sh
# then runs cargo instead, so CI and releases never depend on Forge being up.
#
#   scripts/install-forge.sh             # FORGE_VERSION, default below
#   FORGE_VERSION=v0.1.9 scripts/install-forge.sh
set -u

version="${FORGE_VERSION:-v0.1.8}"
home="${FORGE_HOME:-$HOME/.forge}"
installer="https://raw.githubusercontent.com/0xtlt/forge/$version/install.sh"

warn() {
    if [ -n "${GITHUB_ACTIONS:-}" ]; then
        echo "::warning::$*"
    else
        echo "install-forge: $*" >&2
    fi
}

# install.sh verifies the archive against the release's SHA256SUMS.txt.
if curl --proto '=https' --tlsv1.2 -fsSL --retry 3 "$installer" |
    FORGE_HOME="$home" sh -s -- --version "$version" &&
    "$home/bin/forge" doctor; then
    if [ -n "${GITHUB_PATH:-}" ]; then
        echo "$home/bin" >> "$GITHUB_PATH"
    fi
    "$home/bin/forge" --forge-version
else
    warn "Forge $version did not install; builds fall back to cargo"
fi
exit 0
