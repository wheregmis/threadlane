import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import WebSocket from "ws";

const wrangler = fileURLToPath(new URL("../node_modules/wrangler/bin/wrangler.js", import.meta.url));
const project = fileURLToPath(new URL("../", import.meta.url));
const hex = (length = 32) => randomBytes(length).toString("hex");
const hash = (token) => createHash("sha256").update(token).digest("hex");

async function freePort() {
  const server = createServer();
  await new Promise((resolve, reject) => server.listen(0, "127.0.0.1", resolve).on("error", reject));
  const { port } = server.address();
  await new Promise((resolve, reject) => server.close((err) => err ? reject(err) : resolve()));
  return port;
}

async function start(root, bootstrap) {
  const port = await freePort();
  const envFile = join(root, "relay.env");
  await writeFile(envFile, `RELAY_BOOTSTRAP_TOKEN=${bootstrap}\n`, { mode: 0o600 });
  const child = spawn(process.execPath, [
    wrangler, "dev", "--local", "--ip", "127.0.0.1", "--port", String(port),
    "--env-file", envFile, "--persist-to", join(root, "state"),
    "--show-interactive-dev-session=false", "--log-level", "warn",
  ], { cwd: project, env: { ...process.env, CI: "true", WRANGLER_SEND_METRICS: "false" }, stdio: ["ignore", "pipe", "pipe"] });
  let output = "";
  for (const stream of [child.stdout, child.stderr]) stream.on("data", (chunk) => {
    output = (output + String(chunk)).slice(-8000);
  });
  const exited = new Promise((resolve) => child.once("exit", resolve));
  let stopped = false;
  const stop = async () => {
    if (stopped) return;
    stopped = true;
    if (child.exitCode !== null || child.signalCode !== null) return;
    child.kill("SIGTERM");
    await Promise.race([exited, delay(3000)]);
    if (child.exitCode === null && child.signalCode === null) {
      child.kill("SIGKILL");
      await exited;
    }
  };
  const url = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 120; i++) {
    if (child.exitCode !== null || child.signalCode !== null) break;
    try {
      if ((await fetch(url, { signal: AbortSignal.timeout(250) })).status === 404) return { url, stop };
    } catch { /* starting */ }
    await delay(100);
  }
  await stop();
  throw new Error(`Local Workers runtime did not start.\n${output}`);
}

function endpoint(space, peer = "", suffix = "") {
  return "/v1/spaces/" + space + (peer ? "/peers/" + peer + suffix : "");
}
async function request(base, method, path, token, body) {
  const response = await fetch(base + path, {
    method, headers: {
      ...(token ? { Authorization: "Bearer " + token } : {}),
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  await response.arrayBuffer();
  return response.status;
}

function deadline(promise, message = "Timed out", ms = 4000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(message)), ms);
    promise.then((value) => { clearTimeout(timer); resolve(value); }, (error) => { clearTimeout(timer); reject(error); });
  });
}

const READY = { data: Buffer.from('{"type":"ready"}'), binary: false };
function socket(base, space, peer, role, token) {
  const ws = new WebSocket(base.replace("http:", "ws:") + endpoint(space, peer, "/ws?role=" + role), {
    headers: { Authorization: "Bearer " + token }, handshakeTimeout: 4000, closeTimeout: 1000,
  });
  const queued = [];
  const waiting = [];
  ws.on("message", (data, binary) => {
    const value = { data: Buffer.from(data), binary };
    if (waiting.length) waiting.shift()(value);
    else queued.push(value);
  });
  // Handle errors on every socket, including a deliberate HTTP rejection.
  const opened = new Promise((resolve, reject) => {
    ws.once("open", resolve);
    ws.once("error", reject);
    ws.once("unexpected-response", (_, response) => {
      response.resume();
      reject(new Error("HTTP " + response.statusCode));
      ws.terminate();
    });
  });
  ws.on("error", () => {});
  const closed = new Promise((resolve) => ws.once("close", resolve));
  const next = () => deadline(queued.length ? Promise.resolve(queued.shift()) :
    new Promise((resolve) => waiting.push(resolve)), "No relay message");
  return { ws, opened, closed, next, queued };
}

async function connect(base, space, peer, owner, token) {
  const hub = socket(base, space, peer, "hub", owner);
  await hub.opened;
  const device = socket(base, space, peer, "peer", token);
  await device.opened;
  assert.deepEqual(await hub.next(), READY);
  assert.deepEqual(await device.next(), READY);
  return { hub, device };
}

async function disconnect(hub, device, code = 1000) {
  hub.ws.close(code);
  await deadline(Promise.all([hub.closed, device.closed]), "Both paired sockets must close");
}

async function sqliteFiles(dir) {
  const result = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) result.push(...await sqliteFiles(path));
    else if (entry.name.endsWith(".sqlite")) result.push(path);
  }
  return result;
}

test("real Workers runtime: provisioning, single-use pairing, isolation, binary forwarding, reconnect, revocation and persistence", { timeout: 120_000 }, async (t) => {
  const root = await mkdtemp(join(tmpdir(), "threadlane-relay-test-"));
  let runtime;
  t.after(async () => {
    await runtime?.stop();
    await rm(root, { recursive: true, force: true });
  });
  const bootstrap = hex(), owner = hex(), space = hex(16);
  const peer = hex(16), invite = hex(), device = hex();
  const owner2 = hex(), space2 = hex(16), peer2 = hex(16), invite2 = hex(), device2 = hex();
  const opaque = randomBytes(65_536);
  runtime = await start(root, bootstrap);
  let base = runtime.url;
  const call = (method, path, token, body) => request(base, method, path, token, body);

  assert.equal(await call("POST", endpoint(space), hex(), { ownerHash: hash(owner) }), 401);
  assert.equal(await call("POST", endpoint(space), bootstrap, { ownerHash: hash(owner), extra: "no" }), 400);
  assert.equal(await call("POST", endpoint(space), bootstrap, { ownerHash: hash(bootstrap) }), 400);
  assert.equal(await call("POST", endpoint(space), bootstrap, { ownerHash: "0".repeat(2048) }), 413);
  assert.equal(await call("POST", endpoint(space), bootstrap, { ownerHash: hash(owner) }), 201);
  assert.equal(await call("POST", endpoint(space), bootstrap, { ownerHash: hash(hex()) }), 409);
  assert.equal(await call("POST", endpoint(space2), bootstrap, { ownerHash: hash(owner2) }), 201);
  assert.equal(await call("POST", endpoint(space, peer), owner2, { inviteHash: hash(invite) }), 401);
  assert.equal(await call("POST", endpoint(space, peer), owner, { inviteHash: hash(owner) }), 400);
  assert.equal(await call("POST", endpoint(space, peer), owner, { inviteHash: hash(invite) }), 201);
  assert.equal(await call("POST", endpoint(space, peer), owner, { inviteHash: hash(invite) }), 409);
  assert.equal(await call("POST", endpoint(space2, peer2), owner2, { inviteHash: hash(invite2) }), 201);
  assert.equal(await call("POST", endpoint(space2, peer2, "/claim"), invite, { deviceHash: hash(device2) }), 401);
  assert.equal(await call("POST", endpoint(space, peer, "/claim"), invite, { deviceHash: hash(invite) }), 400);
  assert.equal(await call("POST", endpoint(space, peer, "/claim"), invite, { deviceHash: hash(device) }), 201);
  assert.equal(await call("POST", endpoint(space, peer, "/claim"), invite, { deviceHash: hash(hex()) }), 401);
  assert.equal(await call("POST", endpoint(space2, peer2, "/claim"), invite2, { deviceHash: hash(device2) }), 201);
  assert.equal(await call("GET", endpoint(space, peer, "/ws?role=hub"), owner), 426);

  const rejectedInvite = socket(base, space, peer, "peer", invite);
  await assert.rejects(rejectedInvite.opened, /HTTP 401/);
  const crossSpace = socket(base, space2, peer2, "peer", device);
  await assert.rejects(crossSpace.opened, /HTTP 401/);
  const ownerAsPeer = socket(base, space, peer, "peer", owner);
  await assert.rejects(ownerAsPeer.opened, /HTTP 401/);

  // Distinct pairs, including same-space concurrent claim race.
  const peer3 = hex(16), invite3 = hex(), devices3 = [hex(), hex()];
  assert.equal(await call("POST", endpoint(space, peer3), owner, { inviteHash: hash(invite3) }), 201);
  const claims = await Promise.all(devices3.map((d) =>
    call("POST", endpoint(space, peer3, "/claim"), invite3, { deviceHash: hash(d) })));
  assert.deepEqual([...claims].sort(), [201, 401]);
  const device3 = devices3[claims.indexOf(201)];
  const crossPair = socket(base, space, peer3, "peer", device);
  await assert.rejects(crossPair.opened, /HTTP 401/);
  const loser = socket(base, space, peer3, "peer", devices3[claims.indexOf(401)]);
  await assert.rejects(loser.opened, /HTTP 401/);

  let first = await connect(base, space, peer, owner, device);
  const second = await connect(base, space, peer3, owner, device3);
  const third = await connect(base, space2, peer2, owner2, device2);
  const duplicate = socket(base, space, peer, "hub", owner);
  await assert.rejects(duplicate.opened, /HTTP 409/);
  const duplicateDevice = socket(base, space, peer, "peer", device);
  await assert.rejects(duplicateDevice.opened, /HTTP 409/);

  // Runtime handles protocol heartbeats; application payload must be binary.
  const pong = new Promise((resolve) => first.hub.ws.once("pong", resolve));
  first.hub.ws.ping();
  await deadline(pong, "Heartbeat pong missing");
  first.hub.ws.send(opaque);
  assert.deepEqual(await first.device.next(), { data: opaque, binary: true });
  first.device.ws.send(Buffer.from("reply"));
  assert.deepEqual(await first.hub.next(), { data: Buffer.from("reply"), binary: true });
  await delay(30);
  assert.equal(second.device.queued.length + second.hub.queued.length + third.device.queued.length + third.hub.queued.length, 0);

  first.hub.ws.send("plaintext forbidden");
  assert.deepEqual(await deadline(Promise.all([first.hub.closed, first.device.closed]), "both sockets must close on text frame"), [4002, 4002]);
  assert.equal(first.hub.ws.readyState, WebSocket.CLOSED);
  first = await connect(base, space, peer, owner, device);
  first.hub.ws.send(Buffer.alloc(65_537));
  assert.deepEqual(await deadline(Promise.all([first.hub.closed, first.device.closed]), "both sockets must close on oversized frame"), [4003, 4003]);
  // Unpaired clients cannot submit or queue messages.
  const alone = socket(base, space, peer, "peer", device);
  await alone.opened;
  alone.ws.send(Buffer.from("must not queue"));
  assert.equal(await deadline(alone.closed, "unpaired sender must close"), 4002);

  first = await connect(base, space, peer, owner, device);
  await disconnect(first.hub, first.device);
  first = await connect(base, space, peer, owner, device);
  assert.equal(await call("DELETE", endpoint(space, peer), device), 401);
  assert.equal(await call("DELETE", endpoint(space, peer), owner), 204);
  assert.deepEqual(await deadline(Promise.all([first.hub.closed, first.device.closed]), "revocation must close both sockets"), [4001, 4001]);
  const revoked = socket(base, space, peer, "peer", device);
  await assert.rejects(revoked.opened, /HTTP 401/);
  // Other devices remain connected.
  second.hub.ws.send(Buffer.from("still connected"));
  assert.deepEqual((await second.device.next()).data, Buffer.from("still connected"));
  third.hub.ws.send(Buffer.from("separate space"));
  assert.deepEqual((await third.device.next()).data, Buffer.from("separate space"));
  await disconnect(second.hub, second.device);
  await disconnect(third.hub, third.device);

  const expiredPeer = hex(16), expiredInvite = hex();
  assert.equal(await call("POST", endpoint(space, expiredPeer), owner, { inviteHash: hash(expiredInvite) }), 201);
  await runtime.stop();
  // Inspect only disposable local SQLite files. Simulate elapsed invite time without waiting ten minutes.
  const dbFiles = await sqliteFiles(join(root, "state"));
  let foundSpace = false, foundOther = false;
  for (const path of dbFiles) {
    const raw = await readFile(path);
    assert.equal(raw.includes(opaque.subarray(0, 32)), false);
    for (const secret of [bootstrap, owner, owner2, invite, invite2, device, device2, ...devices3, expiredInvite])
      assert.equal(raw.includes(Buffer.from(secret)), false, "only credential hashes may be persisted");
    const db = new DatabaseSync(path);
    try {
      const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all().map((row) => row.name);
      if (!tables.includes("owner")) continue;
      assert.ok(tables.includes("peers"));
      assert.deepEqual(db.prepare("PRAGMA table_info(peers)").all().map((row) => row.name),
        ["id", "invite_hash", "expires_at", "device_hash"]);
      const stored = db.prepare("SELECT hash FROM owner").get().hash;
      if (stored === hash(owner)) {
        foundSpace = true;
        assert.equal(db.prepare("SELECT id FROM peers WHERE id = ?").get(peer), undefined);
        const storedPeer = db.prepare("SELECT invite_hash, device_hash FROM peers WHERE id = ?").get(peer3);
        assert.equal(storedPeer.invite_hash, null);
        assert.equal(storedPeer.device_hash, hash(device3));
        db.prepare("UPDATE peers SET expires_at = 0 WHERE id = ?").run(expiredPeer);
      } else if (stored === hash(owner2)) foundOther = true;
    } finally { db.close(); }
  }
  assert.ok(foundSpace && foundOther, "both separate Durable Objects must persist control metadata");

  runtime = await start(root, bootstrap);
  base = runtime.url;
  assert.equal(await call("POST", endpoint(space, expiredPeer, "/claim"), expiredInvite, { deviceHash: hash(hex()) }), 401);
  const afterRestart = await connect(base, space, peer3, owner, device3);
  afterRestart.hub.ws.send(Buffer.from("after restart"));
  assert.deepEqual((await afterRestart.device.next()).data, Buffer.from("after restart"));
  const stillRevoked = socket(base, space, peer, "peer", device);
  await assert.rejects(stillRevoked.opened, /HTTP 401/);
  await disconnect(afterRestart.hub, afterRestart.device);

  // The expired invite is pruned, but the one claimed peer still consumes a slot.
  const pending = Array.from({ length: 31 }, () => hex(16));
  for (const id of pending)
    assert.equal(await call("POST", endpoint(space, id), owner, { inviteHash: hash(hex()) }), 201);
  const extra = hex(16);
  assert.equal(await call("POST", endpoint(space, extra), owner, { inviteHash: hash(hex()) }), 429);
  assert.equal(await call("DELETE", endpoint(space, pending[0]), owner), 204);
  assert.equal(await call("POST", endpoint(space, extra), owner, { inviteHash: hash(hex()) }), 201);
});
