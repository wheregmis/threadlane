// Sign-in with the real client and Workers runtime. A local server stands in for Cloudflare Access's signing keys.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash, createSign, generateKeyPairSync, randomBytes } from "node:crypto";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { start } from "./runtime.mjs";

const client = fileURLToPath(new URL("../../relay-client/cli.mjs", import.meta.url));
const AUD = "a".repeat(64), OWNER = "owner@example.com";
const b64 = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
const hash = (text) => createHash("sha256").update(text).digest("hex");

test("a signed-in person approves devices, which then share a key that the relay never had", { timeout: 120_000 }, async (t) => {
  const root = await mkdtemp(join(tmpdir(), "threadlane-login-test-"));
  const children = new Set();
  let runtime;
  const signer = generateKeyPairSync("rsa", { modulusLength: 2048 }), stranger = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const access = createServer((request, response) => {
    if (request.url !== "/cdn-cgi/access/certs") { response.writeHead(404).end(); return; }
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify({ keys: [{ ...signer.publicKey.export({ format: "jwk" }), kid: "one", alg: "RS256" }] }));
  });
  await new Promise((resolve) => access.listen(0, "127.0.0.1", resolve));
  t.after(async () => {
    for (const child of children) child.kill();
    await runtime?.stop();
    access.close();
    await rm(root, { recursive: true, force: true });
  });
  const team = `http://127.0.0.1:${access.address().port}`;
  runtime = await start(root, randomBytes(32).toString("hex"), { ACCESS_TEAM_DOMAIN: team, ACCESS_AUD: AUD });
  const base = runtime.url;

  const now = Math.floor(Date.now() / 1000);
  const jwt = (claims = {}, key = signer.privateKey, head = {}) => {
    const text = `${b64({ alg: "RS256", kid: "one", ...head })}.${b64({ iss: team, aud: [AUD], email: OWNER, iat: now, nbf: now, exp: now + 600, ...claims })}`;
    return `${text}.${createSign("RSA-SHA256").update(text).sign(key).toString("base64url")}`;
  };
  const open = async (link, token = jwt()) => {
    const response = await fetch(link, { headers: token ? { "cf-access-jwt-assertion": token } : {} });
    return { status: response.status, text: await response.text(), headers: response.headers };
  };
  const approve = async (link, { token = jwt(), origin = base } = {}) => {
    const response = await fetch(`${base}/login`, {
      method: "POST", body: new URLSearchParams({ r: new URL(link).searchParams.get("r") }),
      headers: { ...(token ? { "cf-access-jwt-assertion": token } : {}), ...(origin ? { origin } : {}) },
    });
    return { status: response.status, text: await response.text() };
  };

  function run(home, args, program) {
    const child = spawn(program ?? process.execPath, program ? args : [client, ...args], {
      env: { PATH: process.env.PATH, HOME: home, THREADLANE_RELAY_HOME: home, THREADLANE_NO_BROWSER: "1" }, stdio: "pipe",
    });
    children.add(child);
    const p = { child, out: "" };
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (data) => { p.out += data; });
    p.done = new Promise((resolve) => child.once("exit", (code) => { children.delete(child); resolve(code); }));
    p.until = async (pattern) => {
      for (let i = 0; i < 200; i++) { const found = pattern.exec(p.out); if (found) return found; await delay(50); }
      throw new Error(`No ${pattern} in: ${p.out}`);
    };
    p.link = async () => (await p.until(/(http\S+\/login\?r=\S+)/))[1];
    return p;
  }
  const finish = async (home, args) => { const p = run(home, args); return { code: await p.done, out: p.out }; };
  const mac = join(root, "mac"), box = join(root, "box");
  await mkdir(mac, { mode: 0o700 }); await mkdir(box, { mode: 0o700 });

  // Only a token that Access signed for this page and this moment counts, and only one with an email.
  for (const token of ["", "x.y.z", jwt({}, stranger.privateKey), jwt({ aud: ["b".repeat(64)] }), jwt({ iss: "https://other.example" }),
    jwt({ exp: now - 1 }), jwt({ nbf: now + 3600 }), jwt({ email: undefined }), jwt({}, signer.privateKey, { kid: "two" }), jwt({}, signer.privateKey, { alg: "none" })])
    assert.equal((await open(`${base}/login`, token)).status, 403);
  assert.match((await open(`${base}/login`)).text, /owner@example\.com/);

  const early = run(box, ["join", base, "box"]);
  assert.equal((await open(await early.link())).status, 409, "a worker needs a main computer first");
  early.child.kill(); await early.done;

  const signIn = run(mac, ["login", base, "Mac"]);
  const hubLink = await signIn.link();
  const shown = await open(hubLink);
  assert.equal(shown.status, 200);
  assert.match(shown.text, /Approve Mac\?/);
  assert.match(shown.headers.get("content-security-policy"), /frame-ancestors 'none'/);
  for (const bad of [{ token: "" }, { origin: "https://evil.example" }, { origin: "" }]) assert.ok((await approve(hubLink, bad)).status >= 400);
  await delay(2500);
  assert.equal(signIn.child.exitCode, null, "looking at the page approves nothing");
  assert.equal((await approve(hubLink)).status, 200);
  assert.equal((await approve(hubLink)).status, 200, "a second press changes nothing");
  assert.equal(await signIn.done, 0, signIn.out);
  const owner = JSON.parse(await readFile(join(mac, ".threadlane-cloud/owner.json"), "utf8"));
  const forged = JSON.parse(Buffer.from(new URL(hubLink).searchParams.get("r"), "base64url"));
  const other = (change) => `${base}/login?r=${b64({ ...forged, ...change })}`;
  assert.equal((await approve(other({ hash: hash("other") }))).status, 409, "a space keeps its owner");
  for (const change of [{ name: "<b>" }, { id: "x" }, { role: "root" }, { extra: 1 }]) assert.equal((await open(other(change))).status, 400);

  // A wrong code sets nothing up on the device.
  const join1 = run(box, ["join", base, "box"]);
  assert.equal((await approve(await join1.link())).status, 200);
  await join1.until(/type the code/);
  join1.child.stdin.end("AAAA-AAAA-AAAA-AAAA\n");
  assert.equal(await join1.done, 2);
  assert.match(join1.out, /codes differ/);
  assert.equal((await finish(box, ["worker", "box"])).code, 2);
  assert.equal((await finish(mac, ["revoke", "box"])).code, 0);
  assert.match((await finish(mac, ["devices"])).out, /No device/);

  // Someone else who may sign in has an account of their own.
  const join2 = run(box, ["join", base, "box"]);
  const boxLink = await join2.link();
  assert.equal((await approve(boxLink, { token: jwt({ email: "else@example.com" }) })).status, 409);
  assert.equal((await approve(boxLink)).status, 200);
  await join2.until(/type the code/);
  const code = /box {2}Waiting {2}(\S+)/.exec((await finish(mac, ["devices"])).out)[1];
  join2.child.stdin.end(`${code.toLowerCase()}\n`);
  assert.equal(await join2.done, 0, join2.out);
  const asked = JSON.parse(Buffer.from(new URL(boxLink).searchParams.get("r"), "base64url"));
  assert.equal((await fetch(`${base}/v1/logins/${asked.id}`, { headers: { Authorization: `Bearer ${"0".repeat(64)}` } })).status, 401);
  assert.equal((await fetch(`${base}/v1/spaces/${owner.space}/peers`, { headers: { Authorization: `Bearer ${"0".repeat(64)}` } })).status, 401);
  assert.equal((await finish(mac, ["accept", "box"])).code, 0);
  assert.match((await finish(mac, ["devices"])).out, /box {2}Accepted/);
  const theirs = JSON.parse(await readFile(join(box, ".threadlane-cloud/peer-box.json"), "utf8"));
  const ours = JSON.parse(await readFile(join(mac, ".threadlane-cloud/hub-box.json"), "utf8"));
  assert.equal(theirs.key, ours.key);
  assert.equal(ours.keys, undefined, "a machine's settings do not carry the private key");

  // The pair talks through the relay. `cat` stands in for the worker program.
  const program = join(root, "echo");
  await writeFile(program, "#!/bin/sh\nexec cat\n", { mode: 0o700 });
  const worker = spawn(process.execPath, [client, "worker", "box"], {
    env: { PATH: process.env.PATH, HOME: box, THREADLANE_RELAY_HOME: box, THREADLANE_WORKER_PROGRAM: program }, stdio: "ignore",
  });
  children.add(worker);
  const hub = run(mac, ["hub", "box"]);
  hub.child.stdin.write("hello through the relay\n");
  await hub.until(/hello through the relay/);

  assert.equal((await finish(mac, ["revoke", "box"])).code, 0);
  assert.equal(await new Promise((resolve) => worker.once("exit", resolve)), 2, "a revoked device stops");
  assert.match((await finish(mac, ["devices"])).out, /No device/);

  // The Mac app signs in with a helper of its own, and this client can go on with what it stored.
  if (process.platform !== "darwin") return;
  const here = (name) => fileURLToPath(new URL(name, import.meta.url)), helper = join(root, "helper"), app = join(root, "app");
  await mkdir(app, { mode: 0o700 });
  execFileSync("xcrun", ["swiftc", "-swift-version", "5", "-parse-as-library", here("../../ios/Relay.swift"), here("../../relay-client/mac.swift"), "-o", helper], { stdio: "inherit" });
  const window = run(app, ["login", base], helper);
  const { link } = JSON.parse((await window.until(/(.*)\n/))[1]);
  assert.equal((await open(link)).status, 200);
  assert.equal((await approve(link)).status, 200);
  assert.equal(await window.done, 0);
  assert.match(window.out, /\{"done":true\}\n$/);
  const next = await mkdtemp(join(root, "next-")), join3 = run(next, ["join", base, "again"]);
  assert.equal((await approve(await join3.link())).status, 200);
  await join3.until(/type the code/);
  join3.child.stdin.end(`${/again {2}Waiting {2}(\S+)/.exec((await finish(app, ["devices"])).out)[1]}\n`);
  assert.equal(await join3.done, 0, join3.out);
  assert.equal((await finish(app, ["accept", "again"])).code, 0);
  const [one, two] = await Promise.all([join(next, ".threadlane-cloud/peer-again.json"), join(app, ".threadlane-cloud/hub-again.json")].map(async (file) => JSON.parse(await readFile(file, "utf8")).key));
  assert.equal(one, two);
});

test("without Access settings there is no login page", { timeout: 60_000 }, async (t) => {
  const root = await mkdtemp(join(tmpdir(), "threadlane-login-test-"));
  const runtime = await start(root, randomBytes(32).toString("hex"));
  t.after(async () => { await runtime.stop(); await rm(root, { recursive: true, force: true }); });
  assert.equal((await fetch(`${runtime.url}/login`)).status, 404);
});
