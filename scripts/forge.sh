#!/bin/sh
# Runs forge with these arguments, or cargo when forge is not installed.
# Forge-only flags (--llvm, --no-store, --fast) are dropped for cargo, which
# then does the same work with LLVM and its own test harness.
#
#   scripts/forge.sh clippy --workspace --all-targets -- -D warnings
#   scripts/forge.sh build --locked --release --llvm --bin threadlane
set -eu

if command -v forge >/dev/null 2>&1; then
    exec forge "$@"
fi

msg="forge is not installed; running cargo $*"
if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning::$msg"; else echo "$msg" >&2; fi

# Rebuild the argument list without Forge's own flags. Everything after a
# bare `--` belongs to the test binary or rustc, so it is kept as given.
passthrough=
for arg do
    shift
    if [ -z "$passthrough" ]; then
        case "$arg" in
            --llvm|--no-store|--fast|--unwind|--host-macros) continue ;;
            --) passthrough=1 ;;
        esac
    fi
    set -- "$@" "$arg"
done
exec cargo "$@"
