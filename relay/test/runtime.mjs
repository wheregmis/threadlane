import { spawn } from "node:child_process";
import { writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const wrangler = fileURLToPath(new URL("../node_modules/wrangler/bin/wrangler.js", import.meta.url));
const project = fileURLToPath(new URL("../", import.meta.url));

async function freePort() {
  const server = createServer();
  await new Promise((resolve, reject) => server.listen(0, "127.0.0.1", resolve).on("error", reject));
  const { port } = server.address();
  await new Promise((resolve, reject) => server.close((err) => err ? reject(err) : resolve()));
  return port;
}

/** Run the Worker on this computer, with its state under `root`. */
export async function start(root, bootstrap, settings = {}) {
  const port = await freePort();
  const envFile = join(root, "relay.env");
  const lines = Object.entries({ RELAY_BOOTSTRAP_TOKEN: bootstrap, ...settings }).map(([key, value]) => `${key}=${value}\n`);
  await writeFile(envFile, lines.join(""), { mode: 0o600 });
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
