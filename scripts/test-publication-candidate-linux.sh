#!/bin/sh
# Source-only native Linux publication candidate helper prerequisite. All
# fixtures and compiled helpers are private and disposable. No installation,
# live board, source-repository write or publication authority is present.
set -eu
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || exit 77
src=${1:-"$(dirname "$0")/../blood/host-git-linux"}
src=$(realpath "$src")
cache=${THREADLANE_TEST_CACHE:-"$HOME/.cache"}
mkdir -p "$cache"
root=$(mktemp -d "$cache/threadlane-publication-candidate.XXXXXXXX")
trap 'rm -rf -- "$root"' EXIT HUP INT TERM
chmod 700 "$root"
mkdir -m 700 "$root/tools" "$root/repo" "$root/home" "$root/empty"
cc -O2 -Wall -Wextra -Werror "$src/candidate.c" -o "$root/tools/threadlane-candidate-launcher"
cc -O2 -Wall -Wextra -Werror "$src/launcher.c" -o "$root/tools/threadlane-git-launcher"
cc -O2 -Wall -Wextra -Werror -shared -fPIC "$src/guard.c" -o "$root/tools/threadlane-guard.so"
chmod 700 "$root/tools/threadlane-candidate-launcher" "$root/tools/threadlane-git-launcher" "$root/tools/threadlane-guard.so"
launcher="$root/tools/threadlane-candidate-launcher"
guard="$root/tools/threadlane-guard.so"
test "$("$launcher" --version)" = threadlane-publication-candidate-linux-v1
test "$("$root/tools/threadlane-git-launcher" --version)" = threadlane-host-git-linux-v1
repo="$root/repo"; home="$root/home"; empty="$root/empty"
candroot="$home/.threadlane-publication-candidates"
mkdir -m 700 "$candroot"
cand="$candroot/T-1-candidate"
mkdir -m 700 "$cand"
cand_host="$candroot/T-2-host"
mkdir -m 700 "$cand_host"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$repo" init -q -b main
printf 'fixture bytes\n' > "$repo/a.txt"
printf '# a synthetic repository tool must never run\n' > "$repo/.gitattributes"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$repo" add .
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$repo" -c user.name=Fixture -c user.email=fixture@localhost commit -qm Fixture
head=$(env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$repo" rev-parse HEAD)
printf 'synthetic sentinel\n' > "$root/private"
config_before=$(sha256sum "$repo/.git/config" | cut -d' ' -f1)
content_before=$(sha256sum "$repo/a.txt" | cut -d' ' -f1)
box_candidate() {
    /usr/bin/env -i /usr/bin/bwrap --unshare-user --unshare-pid --unshare-ipc --unshare-net \
        --disable-userns --assert-userns-disabled --as-pid-1 --new-session --die-with-parent --cap-drop ALL \
        --tmpfs / --dir /usr --dir /usr/bin --dir /etc \
        --ro-bind /usr/lib /usr/lib --ro-bind /usr/lib64 /usr/lib64 \
        --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
        --ro-bind /usr/bin/git /usr/bin/git --ro-bind /etc/ld.so.cache /etc/ld.so.cache \
        --dev /dev --remount-ro /dev --proc /proc --tmpfs /tmp --remount-ro /tmp \
        --ro-bind "$repo" "$repo" --ro-bind "$empty" /empty \
        --ro-bind "$candroot" "$candroot" --bind "$cand" "$cand" \
        --ro-bind "$launcher" /threadlane-candidate-launcher \
        --ro-bind "${guest_guard:-$guard}" /threadlane-guard.so \
        --remount-ro / --clearenv --chdir / /threadlane-candidate-launcher "$repo" "$cand" "$1" "${2:-}"
}
# Direct unconfined use, wrong mounts and arbitrary operations fail closed.
if "$launcher" "$repo" "$cand" init '' >/dev/null 2>&1; then exit 1; fi
for kind in status merge fetch shell; do
    if box_candidate "$kind" '' >/dev/null 2>&1; then exit 1; fi
done
if box_candidate 'head; /bin/sh' '' >/dev/null 2>&1; then exit 1; fi
# Standard fixed init succeeds with exact guard proof and private Git metadata.
box_candidate init '' >"$root/out" 2>"$root/err"
test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
test -d "$cand/.git" && test ! -L "$cand/.git"
test "$(stat -c '%a' "$cand/.git")" = 700
grep -q 'repositoryformatversion = 0' "$cand/.git/config"
# No inherited descriptor, shell, hook, filter, merge driver or config helper
# is accepted by the fixed launcher. A tampered candidate config is refused.
box_candidate config '' >/dev/null 2>"$root/err"
test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
cp "$cand/.git/config" "$root/config.ok"
printf '\n[merge "evil"]\n\tdriver = /bin/sh -c true\n' >> "$cand/.git/config"
if box_candidate branch '' >"$root/out" 2>"$root/err"; then exit 1; fi
! grep -Fx threadlane-linux-git-guard-v1 "$root/out" >/dev/null 2>&1 || exit 1
cp "$root/config.ok" "$cand/.git/config"
box_candidate branch '' >"$root/out" 2>"$root/err"
test "$(cat "$root/out")" = refs/heads/unborn
test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
# Source and candidate-parent mounts must be read-only; only candidate is writable.
box_rw_source() {
    /usr/bin/env -i /usr/bin/bwrap --unshare-user --unshare-pid --unshare-ipc --unshare-net \
        --disable-userns --assert-userns-disabled --as-pid-1 --new-session --die-with-parent \
        --tmpfs / --dir /usr --dir /usr/bin --dir /etc --ro-bind /usr/lib /usr/lib --ro-bind /usr/lib64 /usr/lib64 \
        --symlink usr/lib /lib --symlink usr/lib64 /lib64 --ro-bind /usr/bin/git /usr/bin/git \
        --ro-bind /etc/ld.so.cache /etc/ld.so.cache --dev /dev --remount-ro /dev --proc /proc \
        --tmpfs /tmp --remount-ro /tmp --bind "$repo" "$repo" --ro-bind "$empty" /empty \
        --ro-bind "$candroot" "$candroot" --bind "$cand" "$cand" \
        --ro-bind "$launcher" /threadlane-candidate-launcher --ro-bind "$guard" /threadlane-guard.so \
        --remount-ro / --clearenv --chdir / /threadlane-candidate-launcher "$repo" "$cand" branch ''
}
box_rw_parent() {
    /usr/bin/env -i /usr/bin/bwrap --unshare-user --unshare-pid --unshare-ipc --unshare-net \
        --disable-userns --assert-userns-disabled --as-pid-1 --new-session --die-with-parent \
        --tmpfs / --dir /usr --dir /usr/bin --dir /etc --ro-bind /usr/lib /usr/lib --ro-bind /usr/lib64 /usr/lib64 \
        --symlink usr/lib /lib --symlink usr/lib64 /lib64 --ro-bind /usr/bin/git /usr/bin/git \
        --ro-bind /etc/ld.so.cache /etc/ld.so.cache --dev /dev --remount-ro /dev --proc /proc \
        --tmpfs /tmp --remount-ro /tmp --ro-bind "$repo" "$repo" --ro-bind "$empty" /empty \
        --bind "$candroot" "$candroot" --bind "$cand" "$cand" \
        --ro-bind "$launcher" /threadlane-candidate-launcher --ro-bind "$guard" /threadlane-guard.so \
        --remount-ro / --clearenv --chdir / /threadlane-candidate-launcher "$repo" "$cand" branch ''
}
if box_rw_source >/dev/null 2>&1; then exit 1; fi
if box_rw_parent >/dev/null 2>&1; then exit 1; fi
# A valid ELF without the expected pre-main constructor never yields proof.
printf '%s\n' 'int inert(void) { return 0; }' > "$root/inert.c"
cc -O2 -Wall -Wextra -Werror -shared -fPIC "$root/inert.c" -o "$root/inert.so"
chmod 700 "$root/inert.so"
guest_guard="$root/inert.so"
if box_candidate branch '' >"$root/out" 2>"$root/err"; then exit 1; fi
! grep -Fx threadlane-linux-git-guard-v1 "$root/out" >/dev/null 2>&1 || exit 1
! grep -Fx threadlane-linux-git-guard-v1 "$root/err" >/dev/null 2>&1 || exit 1
guest_guard=$guard
# Original source config/content stayed exact; no arbitrary host write occurred.
test "$(sha256sum "$repo/.git/config" | cut -d' ' -f1)" = "$config_before"
test "$(sha256sum "$repo/a.txt" | cut -d' ' -f1)" = "$content_before"
test ! -e "$root/private" || test "$(cat "$root/private")" = 'synthetic sentinel'
# Disposable fixture host invocation: the executing launcher self-checks and
# opens the exact guard/Git/loader/bwrap descriptors it passes to bubblewrap.
# This fixture mode is not production invocation authority; its outer path and
# directory mounts remain mutable paths until the documented prerequisites.
launcher_sha=$(sha256sum "$launcher" | cut -d' ' -f1)
guard_sha=$(sha256sum "$guard" | cut -d' ' -f1)
git_sha=$(sha256sum /usr/bin/git | cut -d' ' -f1)
loader_sha=$(sha256sum /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2 | cut -d' ' -f1)
bwrap_sha=$(sha256sum /usr/bin/bwrap | cut -d' ' -f1)
host_candidate() {
    "$launcher" --sandbox "$launcher_sha" "$guard" "$guard_sha" "$git_sha" "$loader_sha" "$bwrap_sha" \
        "$repo" "$cand_host" "$candroot" "$empty" "$1" "${2:-}"
}
host_candidate init '' >"$root/out" 2>"$root/err"
test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
test -d "$cand_host/.git" && test ! -L "$cand_host/.git"
test "$(stat -c '%a' "$cand_host/.git")" = 700
test "$(host_candidate config '' 2>"$root/err")" != '' && test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
test "$(host_candidate branch '' 2>"$root/err")" = refs/heads/unborn
test "$(cat "$root/err")" = threadlane-linux-git-guard-v1
for kind in status merge fetch shell; do
    if host_candidate "$kind" '' >/dev/null 2>&1; then exit 1; fi
done
if host_candidate 'head; /bin/sh' '' >/dev/null 2>&1; then exit 1; fi
# Wrong self, guard, Git, loader, bwrap, operation or noncanonical guard pins
# fail closed before any sandbox mount or source/candidate write.
for bad in \
    "not-a-hex-hash" \
    "$root/tools/threadlane-guard.so"; do
    if "$launcher" --sandbox "$bad" "$guard" "$guard_sha" "$git_sha" "$loader_sha" "$bwrap_sha" \
        "$repo" "$cand_host" "$candroot" "$empty" head '' >/dev/null 2>&1; then exit 1; fi
done
if "$launcher" --sandbox "$launcher_sha" "$guard" "0000" "$git_sha" "$loader_sha" "$bwrap_sha" \
    "$repo" "$cand_host" "$candroot" "$empty" head '' >/dev/null 2>&1; then exit 1; fi
printf ' ' >> "$guard"
if "$launcher" --sandbox "$launcher_sha" "$guard" "$guard_sha" "$git_sha" "$loader_sha" "$bwrap_sha" \
    "$repo" "$cand_host" "$candroot" "$empty" head '' >/dev/null 2>&1; then exit 1; fi
# Restore the guard from the trusted source build, not from the tampered path.
cc -O2 -Wall -Wextra -Werror -shared -fPIC "$src/guard.c" -o "$guard"
chmod 700 "$guard"
test "$(sha256sum "$guard" | cut -d' ' -f1)" = "$guard_sha"
ln -s "$guard" "$root/guard-link.so"
if "$launcher" --sandbox "$launcher_sha" "$root/guard-link.so" "$guard_sha" "$git_sha" "$loader_sha" "$bwrap_sha" \
    "$repo" "$cand_host" "$candroot" "$empty" head '' >/dev/null 2>&1; then exit 1; fi
# The host helper never writes the source repository or an outer sentinel.
test "$(sha256sum "$repo/.git/config" | cut -d' ' -f1)" = "$config_before"
test "$(sha256sum "$repo/a.txt" | cut -d' ' -f1)" = "$content_before"
test ! -e "$root/private" || test "$(cat "$root/private")" = 'synthetic sentinel'
printf 'PASS: fixed publication candidate launcher, exact mount identity, private config/guard handshake, fixture descriptor invocation and operation allowlist\n'
