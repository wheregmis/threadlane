#!/usr/bin/env bash
# Run on an isolated Linux runner. Only the temporary key can start this relay.
set -euo pipefail
cd "$(dirname "$0")/../blood"
# StrictModes checks each parent of the authorized key up to the login home.
root=$(mktemp -d "$HOME/.threadlane-ssh.XXXXXXXX")
trap 'if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; fi; rm -rf "$root"' EXIT
trap 'exit 1' HUP INT TERM
for name in host client; do
  ssh-keygen -q -t ed25519 -N '' -f "$root/$name"
done
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
echo "[127.0.0.1]:$port $(cat "$root/host.pub")" > "$root/known_hosts"
echo "{\"node\":\"fixture\",\"workspace\":\"$root\"}" > "$root/.threadlane-worker.json"
cat > "$root/config" <<EOF
ListenAddress 127.0.0.1
Port $port
HostKey $root/host
PidFile $root/pid
AuthorizedKeysFile $root/client.pub
AllowUsers $(id -un)
AuthenticationMethods publickey
PasswordAuthentication no
KbdInteractiveAuthentication no
DisableForwarding yes
PermitTTY no
ForceCommand THREADLANE_RELAY_HOME=$root "$PWD/threadlane" --relay-stdio fixture
EOF
/usr/sbin/sshd -D -e -f "$root/config" &
server=$!
for _ in {1..50}; do
  [[ -s "$root/pid" ]] && break
  kill -0 "$server"
  sleep .1
done
client=(ssh -F /dev/null -T -p "$port" -i "$root/client" -o IdentitiesOnly=yes
  -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile="$root/known_hosts"
  -o GlobalKnownHostsFile=/dev/null -o ConnectTimeout=5 127.0.0.1)
# An untrusted host must fail before the worker sees a request.
if "${client[@]/UserKnownHostsFile=*/UserKnownHostsFile=/dev/null}" </dev/null; then
  echo 'Unpinned host accepted' >&2
  exit 1
fi
version=$(awk '/^const RELAY_VERSION:/ {print $NF}' relay.blood)
printf '{"version":%s,"node":"fixture"}\n' "$version" | "${client[@]}" |
  python3 -c 'import json,sys; r=json.load(sys.stdin); assert r["node"]=="fixture" and r["version"]==int(sys.argv[1]) and not r["id"]; cap=r["resources"]; assert 0<=cap["cpu"]<=100 and cap["cores"]>0 and cap["memory"]>0 and cap["disk"]>0' "$version"
for bad in '{"version":0,"node":"fixture"}' "{\"version\":$version,\"node\":\"other\"}"; do
  status=0
  printf '%s\n' "$bad" | "${client[@]}" || status=$?
  [[ $status == 2 ]]
done
