#!/bin/sh
# Check build metadata without rebuilding the application or touching the caller's checkout.
set -eu
source=$(cd "$(dirname "$0")/.." && pwd)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$root/repo/blood" "$root/repo/scripts" "$root/repo/pkg/identity" "$root/bin"
cp "$source/scripts/build-blood.sh" "$root/repo/scripts/"
cp "$source/blood/build_stamp.blood" "$root/repo/blood/"
printf '/.worker-build-stamp.lock/\n' > "$root/repo/blood/.gitignore"
printf 'original source\n' > "$root/repo/blood/example.blood"
printf 'workspace\n' > "$root/repo/workspace.blood"
printf 'lock\n' > "$root/repo/package.lock"
printf 'identity\n' > "$root/repo/pkg/identity/identity.blood"
cat > "$root/bin/blood" <<'FAKE'
#!/bin/sh
grep '^const WORKER_BUILD:' build_stamp.blood | sed 's/.*"\([^"]*\)"/\1/'
[ "${FAIL_BUILD:-}" != yes ]
FAKE
chmod +x "$root/bin/blood"
if [ "$(uname -s)" = Darwin ]; then
  mkdir "$root/repo/ios" "$root/repo/relay-client"
  cp "$source/ios/Relay.swift" "$root/repo/ios/"
  cp "$source/relay-client/mac.swift" "$root/repo/relay-client/"
  printf '/threadlane-phone-relay\n' >> "$root/repo/blood/.gitignore"
fi
cd "$root/repo"
git init -q
git add .
git -c user.name=test -c user.email=test@localhost commit -qm fixture
head=$(git rev-parse HEAD)
export PATH="$root/bin:$PATH"
[ "$(scripts/build-blood.sh)" = "$head" ]
[ -z "$(git status --porcelain)" ]
printf 'modified\n' >> blood/example.blood
dirty=$(scripts/build-blood.sh)
case "$dirty" in tree-*) ;; *) exit 1 ;; esac
[ "$dirty" = "$(scripts/build-blood.sh)" ] && [ "$dirty" != "$head" ]
printf 'different\n' >> blood/example.blood
[ "$(scripts/build-blood.sh)" != "$dirty" ]
git restore blood/example.blood
for file in workspace.blood package.lock pkg/identity/identity.blood; do
  printf 'modified\n' >> "$file"
  dirty=$(scripts/build-blood.sh)
  case "$dirty" in tree-*) ;; *) exit 1 ;; esac
  [ "$dirty" = "$(scripts/build-blood.sh)" ] && [ "$dirty" != "$head" ]
  printf 'different\n' >> "$file"
  [ "$(scripts/build-blood.sh)" != "$dirty" ]
  git restore "$file"
  [ "$(scripts/build-blood.sh)" = "$head" ]
done
if FAIL_BUILD=yes scripts/build-blood.sh >/dev/null; then exit 1; fi
grep -q 'const WORKER_BUILD: str = ""' blood/build_stamp.blood
[ ! -e blood/.worker-build-stamp.lock ]
echo 'Clean commit stamp, deterministic dirty source stamp, changed source/workspace/lock/member, failure cleanup: PASS'
