#!/usr/bin/env bash
# Add this computer to itself as a machine, over a real SSH server with temporary keys. Needs no root. The program and
# the board of both ends live in a temporary home.
set -euo pipefail
cd "$(dirname "$0")/../blood"
program=$PWD/threadlane
# StrictModes checks each parent of the authorized key up to the login home.
root=$(mktemp -d "$HOME/.threadlane-join.XXXXXXXX")
end() {
  if [[ -e $here/board/hub ]]; then threadlane "$root" hub stop >/dev/null; fi
  if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; fi
  rm -rf "$root"
}
trap end EXIT
here=$root/here there=$root/there
mkdir -p "$here/.ssh" "$here/board" "$there/.local/bin"
ssh-keygen -q -t ed25519 -N '' -f "$root/host"
ssh-keygen -q -t ed25519 -N '' -f "$here/.ssh/id_ed25519"
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
cat > "$root/sshd" <<EOF
ListenAddress 127.0.0.1
Port $port
HostKey $root/host
PidFile $root/pid
AuthorizedKeysFile $root/allowed
PasswordAuthentication no
KbdInteractiveAuthentication no
SetEnv HOME=$there
# A sign-in starts in the home folder that the system knows.
ForceCommand cd "\$HOME" && exec /bin/sh -c "\$SSH_ORIGINAL_COMMAND"
EOF
/usr/sbin/sshd -D -e -f "$root/sshd" 2>"$root/log" &
server=$!
for _ in {1..50}; do [[ -s $root/pid ]] && break; kill -0 "$server"; sleep .1; done

# SSH itself takes the home folder from the system and not from HOME, so its settings name every file.
cat > "$here/config" <<EOF
IdentityFile $here/.ssh/id_ed25519
IdentitiesOnly yes
UserKnownHostsFile $here/.ssh/known_hosts
GlobalKnownHostsFile /dev/null
EOF
git init --quiet --initial-branch=main "$root/My app"
git -C "$root/My app" -c user.name=t -c user.email=t@localhost commit --quiet --allow-empty -m start
mkdir "$root/plain"

threadlane() { (cd "$1" && shift && env -u THREADLANE_WORKSPACE HOME="$here" THREADLANE_BLOOD_HOME="$here/board" THREADLANE_SSH_CONFIG="$here/config" "$program" "$@" 2>&1) || true; }
says() { if ! grep -qF -- "$1" <<<"$out"; then echo "Expected '$1' in: $out" >&2; exit 1; fi; echo "ok: $1"; }
add() { out=$(threadlane "$1" machines add "$(id -un)@127.0.0.1:$port" box "${@:2}"); }

threadlane "$root/My app" add "Try it" >/dev/null
# A computer that SSH has not met waits for a yes, and another key than the one shown does not count.
add "$root/My app"; says "has not connected to box before"
key=$(grep -o 'SHA256:[^ ]*' <<<"$out" | head -1 | sed 's/\.$//')
[[ $key == "$(ssh-keygen -lf "$root/host.pub" | cut -d' ' -f2)" ]]
[[ ! -e $here/.ssh/known_hosts ]]
add "$root/My app" --trust SHA256:other; says "could not be saved"
add "$root/My app" --trust "$key"; says "ssh-copy-id box"
[[ $(grep -c '^Host box$' "$here/config") == 1 ]]

cp "$here/.ssh/id_ed25519.pub" "$root/allowed"
cp "$program" "$there/.local/bin/threadlane-blood"
# An agent that only says where it works. It is found through the login shell there, and is not signed in at first.
mkdir "$there/tools"
cat > "$there/tools/codex" <<'EOF'
#!/bin/sh
if [ "$1" = login ]; then [ -e "$HOME/signed" ]; exit; fi
echo '{"type":"thread.started","thread_id":"s-1"}'
printf '{"type":"item.completed","item":{"type":"agent_message","text":"I am in %s"}}\n' "$(git rev-parse --path-format=absolute --git-common-dir)"
EOF
chmod +x "$there/tools/codex"
echo "echo Welcome; PATH=$there/tools:\$PATH" > "$there/.bash_profile"
add "$root/My app"; says "box is ready"; says "codex login"
touch "$there/signed"
[[ $(git -C "$there/threadlane/My-app" log --format=%s) == start ]]
[[ $(stat -c %a "$there/.threadlane-worker.json") == 600 ]]
# Again finds the same folder, and a second project gets its own.
add "$root/My app"; says "box is ready"
git clone --quiet "$root/My app" "$root/second"
git -C "$root/second" remote remove origin
threadlane "$root/second" add "Another" >/dev/null
add "$root/second"; says "box is ready"
[[ $(ls "$there/threadlane") == $'My-app\nsecond' ]]
python3 - "$there" <<'EOF'
import json, sys
c = json.load(open(sys.argv[1] + "/.threadlane-worker.json"))
assert c["node"] == "box" and [p["dir"].rsplit("/", 1)[1] for p in c["projects"]] == ["My-app", "second"], c
EOF
threadlane "$root/plain" add "No repository" >/dev/null
add "$root/plain"; says "is not a Git repository"
# Each project's work runs in its own folder there.
threadlane "$root/second" run T-2 codex --on box >/dev/null
threadlane "$root/My app" run T-1 codex --on box >/dev/null
for _ in {1..60}; do
  out=$(threadlane "$root/second" show T-2; threadlane "$root/My app" show T-1)
  [[ $(grep -c 'I am in' <<<"$out") == 2 ]] && break
  sleep .5
done
says "I am in $there/threadlane/second/.git"
says "I am in $there/threadlane/My-app/.git"
# A project that was not set up there does not start in another one's folder.
git clone --quiet "$root/My app" "$root/third"
threadlane "$root/third" add "Elsewhere" >/dev/null
threadlane "$root/third" run T-4 codex --on box >/dev/null
sleep 1
out=$(threadlane "$root/third" show T-4); says "third is not set up on box"
# Another computer's worker is not taken over.
sed -i 's/"node":"box"/"node":"mini"/' "$there/.threadlane-worker.json"
add "$root/second"; says "already set up under the name mini"
