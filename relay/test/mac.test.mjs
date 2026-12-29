// Pairing an iPhone by QR code: the Mac app's helper and the iPhone app's Swift code with the real Workers runtime.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { connect as dial, createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { start } from "./runtime.mjs";

const here = (name) => fileURLToPath(new URL(name, import.meta.url));
const client = here("../../relay-client/cli.mjs");
const LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

test("an iPhone pairs with the Mac by scanning one code", { skip: process.platform !== "darwin" && "needs Swift", timeout: 60_000 }, async (t) => {
  const root = await mkdtemp(join(tmpdir(), "threadlane-mac-test-")), home = join(root, "home"), board = join(root, "board");
  const helper = join(root, "helper"), phone = join(root, "phone"), cloud = join(home, ".threadlane-cloud"), children = new Set();
  let runtime, door;
  t.after(async () => {
    for (const child of children) child.kill();
    door?.close();
    await runtime?.stop();
    await rm(root, { recursive: true, force: true });
  });
  await mkdir(home, { mode: 0o700 }); await mkdir(board);
  for (const [main, to] of [["../../relay-client/mac.swift", helper], ["../../relay-client/test/phone.swift", phone]])
    execFileSync("xcrun", ["swiftc", "-swift-version", "5", "-parse-as-library", here("../../ios/Relay.swift"), here(main), "-o", to], { stdio: "inherit" });
  const bootstrap = randomBytes(32).toString("hex");
  runtime = await start(root, bootstrap);
  const env = { PATH: process.env.PATH, HOME: home, THREADLANE_RELAY_HOME: home, THREADLANE_NO_BROWSER: "1" };

  // Each program says one thing per line.
  function run(program, ...args) {
    const child = spawn(program, args, { env, stdio: ["pipe", "pipe", "inherit"] });
    children.add(child);
    let out = "";
    child.stdout.on("data", (data) => { out += data; });
    const done = new Promise((resolve) => child.once("close", () => { children.delete(child); resolve(out.trim()); }));
    const line = async (n) => {
      for (let i = 0; i < 400; i++) { const lines = out.split("\n"); if (lines.length > n + 1) return lines[n]; await delay(50); }
      throw new Error(`No line ${n} from ${args[0]}`);
    };
    return { child, done, line, said: async (n) => JSON.parse(await line(n)) };
  }
  const until = async (what) => { for (let i = 0; i < 300; i++) { if (await what()) return; await delay(100); } throw new Error(`Never happened: ${what}`); };
  const files = () => readdirSync(cloud).filter((name) => name.startsWith("hub-"));
  const claim = (text) => run(phone, "claim", text).done;

  // This relay has no sign-in, so the Node client makes the space. login.test.mjs covers the page.
  const init = spawn(process.execPath, [client, "init", runtime.url], { env, stdio: ["pipe", "ignore", "inherit"] });
  init.stdin.end(bootstrap);
  assert.equal(await new Promise((resolve) => init.once("exit", resolve)), 0);

  // The phone switch: it wants its code, then answers in capitals.
  const heard = [];
  door = createServer((socket) => { let first = true; socket.on("error", () => {}).on("data", (data) => {
    const text = String(data); heard.push(text);
    if (first) { first = false; if (text.length > 17) socket.write(text.slice(17).toUpperCase()); } else socket.write(text.toUpperCase());
  }); });
  let at = 0;
  for (;; at++) if (await new Promise((resolve) => door.once("error", () => resolve(false)).listen(47264 + at, "127.0.0.1", () => resolve(true)))) break;
  const code = LETTERS[at] + "CDEFGHJKMNPQRST";
  await writeFile(join(board, "phone.json"), JSON.stringify({ on: true, code }));
  const read = async (shown) => run(phone, "read", JSON.stringify(shown.qr)).done;
  const present = () => existsSync(join(board, "phones-on")) ? JSON.parse(readFileSync(join(board, "phones-on"), "utf8")).names : [];

  // A code that nobody scanned ends with the dialog.
  const first = run(helper, "invite"), unused = await read(await first.said(0));
  assert.match(unused, /^tl1\./);
  assert.equal(files().length, 1);
  assert.equal(statSync(join(cloud, files()[0])).mode & 0o077, 0);
  first.child.stdin.end();
  await first.done;
  assert.deepEqual(files(), []);
  assert.match(await claim(unused), /used already or has expired/);

  // Scanned, claimed once, and connected with the switch.
  let serve = run(helper, "serve", board);
  const second = run(helper, "invite"), shown = await second.said(0), text = await read(shown);
  const pairing = await claim(text);
  assert.equal(JSON.parse(pairing).url, runtime.url);
  assert.match(await claim(text), /used already or has expired/);
  async function talk(word) {
    const app = run(phone, "door", pairing), [port, own] = (await app.line(0)).split(" ");
    const socket = dial(Number(port), "127.0.0.1");
    let got = "";
    socket.on("error", () => {}).on("data", (data) => { got += data; }).write(`${own}\n${word}`);
    const closed = new Promise((resolve) => socket.once("close", resolve));
    return { app, socket, closed, got: () => got, end: () => { socket.destroy(); app.child.kill(); } };
  }
  let session = await talk("hello");
  await until(() => session.got() === "HELLO");
  assert.ok(heard[0].startsWith(`${code}\n`));
  assert.deepEqual(await second.said(1), { done: true });
  await second.done;
  await until(() => present().includes(shown.name));
  const kept = JSON.parse(readFileSync(join(cloud, `hub-${shown.name}.json`), "utf8"));
  assert.ok(kept.phone === true && !("until" in kept) && !JSON.stringify(kept).includes(JSON.parse(pairing).token));

  // The app closes and opens, and so does the Mac's side.
  session.end();
  await until(() => !present().includes(shown.name));
  serve.child.stdin.end();
  await serve.done;
  serve = run(helper, "serve", board);
  session = await talk("again");
  await until(() => session.got() === "AGAIN");
  // Far more than a frame each way, as a real board is.
  const much = 2_600_000;
  session.socket.write("x".repeat(much));
  await until(() => session.got().length >= 5 + much);
  assert.ok(session.got() === "AGAIN" + "X".repeat(much));

  // Neither kind of code works for the other.
  const node = (args, input = "") => new Promise((resolve) => {
    const child = spawn(process.execPath, [client, ...args], { env, stdio: "pipe" });
    let out = ""; for (const s of [child.stdout, child.stderr]) s.on("data", (data) => { out += data; });
    child.once("close", () => resolve(out.trim())); child.stdin.end(input);
  });
  assert.match(await claim(await node(["invite", "box"])), /for a worker, not for an iPhone/);
  assert.equal(files().length, 2);
  const third = run(helper, "invite"), other = await read(await third.said(0));
  assert.match(await node(["claim"], other), /for an iPhone, not for a worker/);
  assert.match(await node(["check", shown.name]), /phone, not a worker/);
  third.child.stdin.end();
  await third.done;
  assert.match(await claim("https://example.com"), /not a code from Threadlane/);

  // Removed while it is connected: the session ends, and the phone does not get in again.
  assert.deepEqual(JSON.parse(await run(helper, "remove", shown.name).done), { done: true });
  await session.closed;
  session.end();
  await until(() => !present().includes(shown.name));
  assert.ok(!files().includes(`hub-${shown.name}.json`));
  session = await talk("hello?");
  await session.closed;
  assert.equal(session.got(), "");
  session.end();
  assert.match(JSON.parse(await run(helper, "remove", "box").done).problem, /no iPhone/);

  // An app that was stopped while it showed a code leaves its file behind.
  await writeFile(join(cloud, "hub-iPhone-0000.json"), JSON.stringify({ ...kept, peer: "a".repeat(32), until: 1 }), { mode: 0o600 });
  await until(() => !files().includes("hub-iPhone-0000.json"));

  // Sign-in: refused twice on one Mac, and a canceled one leaves nothing.
  assert.match(JSON.parse(await run(helper, "login", runtime.url).done).problem, /signed in to a relay already/);
  await rm(join(cloud, "owner.json"));
  const login = run(helper, "login", runtime.url), { link } = await login.said(0);
  const ask = JSON.parse(Buffer.from(new URL(link).searchParams.get("r"), "base64url"));
  assert.deepEqual([ask.role, Object.keys(ask).sort().join(" ")], ["hub", "hash id name pub role"]);
  login.child.stdin.end();
  assert.deepEqual(JSON.parse(await login.done), { link });
  assert.ok(!existsSync(join(cloud, "owner.json")));
  assert.match(JSON.parse(await run(helper, "login", "http://relay.example").done).problem, /Type the address/);
});
