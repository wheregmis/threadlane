#!/bin/sh
# Exercises blood/install.sh's existing CLI probe with a disposable HOME/PATH,
# a fake uname and a network guard. No live installation or network is used.
set -eu
cd "$(dirname "$0")/.."
root=$(mktemp -d "${TMPDIR:-/tmp}/threadlane-install-probe.XXXXXX")
cleanup() { rm -rf "$root"; }
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
fail() { echo "test-install-existing-cli: $*" >&2; exit 1; }

fake="$root/fake-bin"
mkdir -p "$fake"
cat > "$fake/uname" <<'SH'
#!/bin/sh
case "${1:-}" in
  -s) printf '%s\n' Linux ;;
  -m) printf '%s\n' x86_64 ;;
  *) printf '%s\n' Linux ;;
esac
SH
cat > "$fake/curl" <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_CURL_LOG"
exit 97
SH
cat > "$fake/minisign" <<'SH'
#!/bin/sh
exit 0
SH
chmod +x "$fake/uname" "$fake/curl" "$fake/minisign"

snapshot() {
  ( cd "$1" && find . -print | LC_ALL=C sort | while IFS= read -r path; do
      if [ -L "$path" ]; then
        printf 'link %s -> %s\n' "$path" "$(readlink "$path")"
      elif [ -d "$path" ]; then
        printf 'dir %s\n' "$path"
      else
        printf 'file %s %s\n' "$path" "$(cksum < "$path")"
      fi
    done )
}

new_case() {
  c="$root/$1"
  mkdir -p "$c/home/.local/bin"
}

installer_cli() {
  cat > "$c/home/.local/bin/threadlane"
  chmod +x "$c/home/.local/bin/threadlane"
}

run_install() {
  c="$root/$1"
  snapshot "$c/home" > "$c/before"
  if env PATH="$fake:$PATH" HOME="$c/home" XDG_DATA_HOME="$c/home/.local/share" \
    THREADLANE_BIN_DIR="$c/home/.local/bin" THREADLANE_RELEASES="file://$c/release" \
    FIXTURE_CURL_LOG="$c/curl.log" FIXTURE_PROBE_LOG="$c/probe.log" \
    sh blood/install.sh > "$c/stdout" 2> "$c/stderr"; then
    rc=0
  else
    rc=$?
  fi
  snapshot "$c/home" > "$c/after"
}

assert_unchanged() {
  cmp -s "$c/before" "$c/after" || fail "$1: existing installation changed"
  [ ! -e "$c/curl.log" ] || fail "$1: installer attempted a download"
}

assert_safe_failure() {
  [ "$rc" -eq 1 ] || fail "$1: installer exited $rc instead of 1"
  if grep -q 'older Rust version\|hub uninstall\|delete ' "$c/stderr"; then
    fail "$1: gave migration or deletion advice for an unverified command"
  fi
  grep -q 'Inspect it with: ls -l' "$c/stderr" || fail "$1: missing inspection guidance"
  assert_unchanged "$1"
}

# A successful, well-formed numeric Blood version passes the probe and proceeds
# to the (guarded) release download.
new_case valid_blood
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
if [ "$*" = "--version" ]; then printf '%s\n' 0.3.0; exit 0; fi
exit 2
SH
run_install valid_blood
[ "$rc" -eq 1 ] || fail "valid Blood: expected guarded download failure, got $rc"
grep -q 'cannot find a release' "$c/stderr" || fail "valid Blood: did not proceed to download"
[ -e "$c/curl.log" ] || fail "valid Blood: did not attempt the guarded release download"
grep -q 'threadlane-release.json' "$c/curl.log" || fail "valid Blood: wrong download attempted"
if grep -q 'unrecognized\|could not probe\|older Rust version' "$c/stderr"; then
  fail "valid Blood: valid version was rejected"
fi
[ "$(cat "$c/probe.log")" = "--version" ] || fail "valid Blood: probe used unexpected arguments"
cmp -s "$c/before" "$c/after" || fail "valid Blood: existing command changed before download failed"

# The positively identified legacy Rust clap output keeps the migration advice.
new_case legacy_rust
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 'threadlane 0.1.84'
exit 0
SH
run_install legacy_rust
[ "$rc" -eq 1 ] || fail "legacy Rust: expected exit 1, got $rc"
grep -q 'older Rust version' "$c/stderr" || fail "legacy Rust: did not name the Rust app"
grep -q "hub uninstall" "$c/stderr" || fail "legacy Rust: missing existing migration guidance"
assert_unchanged legacy_rust

# A failed probe with loader stderr is not called Rust and keeps stderr visible.
new_case loader_failure
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 'threadlane: error while loading shared libraries: libmissing.so: cannot open shared object file' >&2
exit 127
SH
run_install loader_failure
assert_safe_failure loader_failure
grep -q 'exit status 127' "$c/stderr" || fail "loader failure: probe exit status missing"
grep -q 'libmissing.so' "$c/stderr" || fail "loader failure: probe stderr was discarded"
grep -q 'could not probe' "$c/stderr" || fail "loader failure: diagnostic missing"

# Legacy-looking stdout with a nonzero status is not a successful legacy probe.
new_case legacy_prefix_nonzero
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 'threadlane 0.1.84'
exit 1
SH
run_install legacy_prefix_nonzero
assert_safe_failure legacy_prefix_nonzero
grep -q 'failed with exit status 1' "$c/stderr" || fail "legacy prefix nonzero: status missing"

# Empty and unknown successful output must stop without migration instructions.
new_case empty_success
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
exit 0
SH
run_install empty_success
assert_safe_failure empty_success
grep -q 'printed no version' "$c/stderr" || fail "empty success: empty output not named"

new_case unknown_success
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 'threadlane 9.9.9'
exit 0
SH
run_install unknown_success
assert_safe_failure unknown_success
grep -q 'unrecognized version' "$c/stderr" || fail "unknown success: unknown output not named"

# Numeric-looking stdout with a nonzero status is a failed probe.
new_case numeric_nonzero
installer_cli <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 0.3.0
exit 7
SH
run_install numeric_nonzero
assert_safe_failure numeric_nonzero
grep -q 'exit status 7' "$c/stderr" || fail "numeric nonzero: probe exit status missing"

# Successfully printed malformed versions are not accepted as Blood versions
# and are not mistaken for the legacy Rust family.
malformed_n=0
for bad in '0.3' '0.3.x' '0.3.0.1' '0.3.0 extra' ' 0.3.0' 'threadlane 0.1.x' 'threadlane 0.1.85'; do
  malformed_n=$((malformed_n + 1))
  case_name="malformed_$malformed_n"
  new_case "$case_name"
  cat > "$c/home/.local/bin/threadlane" <<SH
#!/bin/sh
printf '%s\n' "\$*" >> "\$FIXTURE_PROBE_LOG"
printf '%s\n' '$bad'
exit 0
SH
  chmod +x "$c/home/.local/bin/threadlane"
  run_install "$case_name"
  assert_safe_failure "$case_name"
  grep -q 'unrecognized version' "$c/stderr" || fail "$case_name: malformed version accepted"
done

# A dangling shim is detected without running it or replacing it.
new_case dangling_link
ln -s "$c/home/missing-target" "$c/home/.local/bin/threadlane"
run_install dangling_link
[ "$rc" -eq 1 ] || fail "dangling link: expected exit 1, got $rc"
grep -q 'symbolic link that does not resolve' "$c/stderr" || fail "dangling link: not reported honestly"
if grep -q 'older Rust version\|hub uninstall\|delete ' "$c/stderr"; then
  fail "dangling link: gave migration or deletion advice"
fi
grep -q 'Inspect it with: ls -l' "$c/stderr" || fail "dangling link: missing inspection guidance"
[ -L "$c/home/.local/bin/threadlane" ] || fail "dangling link: symlink was replaced"
[ "$(readlink "$c/home/.local/bin/threadlane")" = "$c/home/missing-target" ] || fail "dangling link: target changed"
[ ! -e "$c/probe.log" ] || fail "dangling link: probe was run"
assert_unchanged dangling_link

# A symlink to an unknown CLI stays a symlink and its target stays untouched.
new_case symlink_unknown
mkdir -p "$c/home/lib"
cat > "$c/home/lib/threadlane-real" <<'SH'
#!/bin/sh
printf '%s\n' "$*" >> "$FIXTURE_PROBE_LOG"
printf '%s\n' 'mystery 1.2.3'
exit 0
SH
chmod +x "$c/home/lib/threadlane-real"
ln -s "$c/home/lib/threadlane-real" "$c/home/.local/bin/threadlane"
run_install symlink_unknown
assert_safe_failure symlink_unknown
grep -q 'unrecognized version' "$c/stderr" || fail "symlink unknown: unknown output not named"
[ -L "$c/home/.local/bin/threadlane" ] || fail "symlink unknown: symlink was replaced"
[ "$(readlink "$c/home/.local/bin/threadlane")" = "$c/home/lib/threadlane-real" ] || fail "symlink unknown: target changed"

echo "install.sh existing CLI probe tests passed."
