import { DurableObject } from "cloudflare:workers";

type Environment = Cloudflare.Env & { RELAY_BOOTSTRAP_TOKEN?: string };
type Role = "hub" | "peer";
type Action = "create" | "invite" | "claim" | "revoke" | "connect";
type Route = { space: string; action: Action; peer: string; role?: Role };

const ID = /^[a-f0-9]{32}$/;
const TOKEN = /^[a-f0-9]{64}$/;
const INVITE_LIFETIME = 10 * 60_000;
const MAX_PEERS = 32;
const MAX_BODY = 1024;
const MAX_FRAME = 65_536;
const WINDOW_MS = 10_000;
const MAX_WINDOW_FRAMES = 4096;
const MAX_WINDOW_BYTES = 128 * 1024 * 1024;
const encoder = new TextEncoder();

function route(request: Request): Route | undefined {
  const url = new URL(request.url);
  const segments = url.pathname.split("/");
  const [, version, spaces, space, peers, peer, tail] = segments;
  if (version !== "v1" || spaces !== "spaces" || !ID.test(space ?? "")) return;
  if (segments.length === 4 && request.method === "POST" && !url.search)
    return { space, action: "create", peer: "" };
  if (peers !== "peers" || !ID.test(peer ?? "")) return;
  if (segments.length === 6 && !url.search) {
    if (request.method === "POST") return { space, peer, action: "invite" };
    if (request.method === "DELETE") return { space, peer, action: "revoke" };
  }
  if (segments.length === 7 && tail === "claim" && request.method === "POST" && !url.search)
    return { space, peer, action: "claim" };
  const role = url.searchParams.get("role");
  if (segments.length === 7 && tail === "ws" && request.method === "GET" &&
      (role === "hub" || role === "peer") && [...url.searchParams].length === 1)
    return { space, peer, role, action: "connect" };
}

function bearer(request: Request): string | undefined {
  const value = request.headers.get("authorization") ?? "";
  const token = value.startsWith("Bearer ") ? value.slice(7) : "";
  return TOKEN.test(token) ? token : undefined;
}

async function tokenHash(token: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", encoder.encode(token));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function matches(expected: string | null | undefined, actual: string): boolean {
  // Both hashes have a fixed, public length; compare without timing leakage.
  return !!expected && TOKEN.test(expected) &&
    crypto.subtle.timingSafeEqual(encoder.encode(expected), encoder.encode(actual));
}

async function bootstrapAllowed(token: string, env: Environment): Promise<boolean> {
  const secret = env.RELAY_BOOTSTRAP_TOKEN;
  return !!secret && TOKEN.test(secret) && matches(await tokenHash(secret), await tokenHash(token));
}

function error(status: number): Response {
  const messages: Record<number, string> = {
    400: "Invalid request", 401: "Unauthorized", 404: "Not found",
    409: "Conflict", 413: "Too large", 426: "WebSocket upgrade required",
    429: "Rate limit exceeded", 503: "Unavailable",
  };
  return Response.json({ error: messages[status] ?? "Unavailable" }, {
    status, headers: { "Cache-Control": "no-store" },
  });
}
function created(): Response {
  return Response.json({}, { status: 201, headers: { "Cache-Control": "no-store" } });
}

/** Only exact one-field JSON objects with a 256-bit hash are accepted; do not buffer arbitrary request bodies. */
async function readHash(request: Request, field: string): Promise<string | Response> {
  const size = request.headers.get("content-length");
  if (size !== null && (!/^\d+$/.test(size) || Number(size) > MAX_BODY)) return error(413);
  if (!request.body || request.headers.get("content-type")?.split(";")[0]?.trim().toLowerCase() !== "application/json")
    return error(400);
  const reader = request.body.getReader();
  const bytes = new Uint8Array(MAX_BODY);
  let length = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      if (length + value.byteLength > MAX_BODY) {
        await reader.cancel();
        return error(413);
      }
      bytes.set(value, length);
      length += value.byteLength;
    }
    const value: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes.subarray(0, length)));
    if (!value || typeof value !== "object" || Array.isArray(value) || Object.keys(value).length !== 1)
      return error(400);
    const hash = (value as Record<string, unknown>)[field];
    return typeof hash === "string" && TOKEN.test(hash) ? hash : error(400);
  } catch {
    return error(400);
  } finally {
    reader.releaseLock();
  }
}

type Peer = { invite_hash: string | null; expires_at: number; device_hash: string | null };
type Attachment = {
  peer: string; role: Role; session: string | null;
  windowStart: number; frameCount: number; byteCount: number;
};

export class RelaySpace extends DurableObject<Environment> {
  private ownerHash(): string | undefined {
    // Random unprovisioned IDs never create durable tables or credentials.
    const exists = this.ctx.storage.sql.exec("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'owner'").toArray();
    if (!exists.length) return;
    return this.ctx.storage.sql.exec<{ hash: string }>("SELECT hash FROM owner WHERE id = 1").toArray()[0]?.hash;
  }

  private peer(id: string): Peer | undefined {
    return this.ctx.storage.sql.exec<Peer>(
      "SELECT invite_hash, expires_at, device_hash FROM peers WHERE id = ?", id,
    ).toArray()[0];
  }

  async fetch(request: Request): Promise<Response> {
    try {
      const parsed = route(request);
      const token = bearer(request);
      if (!parsed) return error(404);
      if (!token) return error(401);
      if (parsed.action === "create") {
        if (!(await bootstrapAllowed(token, this.env))) return error(401);
        const hash = await readHash(request, "ownerHash");
        if (typeof hash !== "string") return hash;
        if (matches(hash, await tokenHash(token))) return error(400);
        // Synchronous SQLite plus a transaction ensures concurrent creates never replace an owner.
        if (this.ownerHash()) return error(409);
        this.ctx.storage.transactionSync(() => {
          this.ctx.storage.sql.exec("CREATE TABLE owner (id INTEGER PRIMARY KEY CHECK (id = 1), hash TEXT NOT NULL)");
          this.ctx.storage.sql.exec("CREATE TABLE peers (id TEXT PRIMARY KEY, invite_hash TEXT, expires_at INTEGER NOT NULL, device_hash TEXT)");
          this.ctx.storage.sql.exec("INSERT INTO owner (id, hash) VALUES (1, ?)", hash);
        });
        return created();
      }

      const hash = await tokenHash(token);
      switch (parsed.action) {
        case "invite": {
          if (!matches(this.ownerHash(), hash)) return error(401);
          const invite = await readHash(request, "inviteHash");
          if (typeof invite !== "string") return invite;
          if (matches(invite, hash)) return error(400);
          // Delete expired, not-yet-claimed invitations rather than growing storage forever.
          this.ctx.storage.sql.exec("DELETE FROM peers WHERE device_hash IS NULL AND expires_at <= ?", Date.now());
          if (this.peer(parsed.peer)) return error(409);
          const count = this.ctx.storage.sql.exec<{ count: number }>("SELECT COUNT(*) AS count FROM peers").one().count;
          if (count >= MAX_PEERS) return error(429);
          this.ctx.storage.sql.exec("INSERT INTO peers (id, invite_hash, expires_at) VALUES (?, ?, ?)",
            parsed.peer, invite, Date.now() + INVITE_LIFETIME);
          return created();
        }
        case "claim": {
          if (!this.ownerHash()) return error(401);
          const valid = () => {
            const peer = this.peer(parsed.peer);
            return !!peer && !peer.device_hash && peer.expires_at > Date.now() && matches(peer.invite_hash, hash);
          };
          if (!valid()) return error(401);
          const device = await readHash(request, "deviceHash");
          if (typeof device !== "string") return device;
          if (!valid()) return error(401);
          // Do not permit using the invitation secret as a lasting device credential.
          if (matches(device, hash) || matches(this.ownerHash(), device)) return error(400);
          // No await between check and synchronous update: one claim wins.
          this.ctx.storage.sql.exec("UPDATE peers SET device_hash = ?, invite_hash = NULL, expires_at = 0 WHERE id = ?",
            device, parsed.peer);
          return created();
        }
        case "revoke": {
          if (!matches(this.ownerHash(), hash)) return error(401);
          this.ctx.storage.sql.exec("DELETE FROM peers WHERE id = ?", parsed.peer);
          for (const socket of this.ctx.getWebSockets(parsed.peer)) this.close(socket, 4001, "Device revoked");
          return new Response(null, { status: 204, headers: { "Cache-Control": "no-store" } });
        }
        case "connect": {
          if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") return error(426);
          const owner = this.ownerHash();
          if (!owner) return error(401);
          const peer = this.peer(parsed.peer);
          if (!peer?.device_hash || !matches(parsed.role === "hub" ? owner : peer.device_hash, hash))
            return error(401);
          return this.openPair(parsed.peer, parsed.role!);
        }
      }
    } catch {
      // No request, exception body, payload or credential is logged.
      return error(503);
    }
  }

  private attachment(socket: WebSocket): Attachment | undefined {
    return socket.deserializeAttachment() as Attachment | undefined;
  }

  private active(peer: string, role: Role): WebSocket | undefined {
    return this.ctx.getWebSockets(`${peer}:${role}`).find((socket) => socket.readyState === WebSocket.OPEN);
  }

  private openPair(peer: string, role: Role): Response {
    if (this.active(peer, role)) return error(409);
    const pair = new WebSocketPair();
    const server = pair[1];
    server.binaryType = "arraybuffer";
    this.ctx.acceptWebSocket(server, [peer, `${peer}:${role}`]);
    server.serializeAttachment({ peer, role, session: null, windowStart: 0, frameCount: 0, byteCount: 0 } satisfies Attachment);

    const other = this.active(peer, role === "hub" ? "peer" : "hub");
    if (other) {
      const b = this.attachment(other);
      if (!b || b.session) {
        // Its previous counterpart disconnected, but its close event is still in flight.
        // Never reuse an established endpoint for a fresh encryption session.
        this.closePair(other, 4000, "Peer disconnected");
        return new Response(null, { status: 101, webSocket: pair[0] });
      }
      const a = this.attachment(server)!;
      const session = crypto.randomUUID();
      // Both attachments survive hibernation. A stale socket's close cannot end a later pair.
      server.serializeAttachment({ ...a, session });
      other.serializeAttachment({ ...b, session, windowStart: 0, frameCount: 0, byteCount: 0 });
      try {
        const message = JSON.stringify({ type: "ready" });
        other.send(message);
        server.send(message);
      } catch {
        this.closePair(server, 4005, "Connection lost");
      }
    }
    return new Response(null, { status: 101, webSocket: pair[0] });
  }

  webSocketMessage(socket: WebSocket, message: string | ArrayBuffer): void {
    try {
      const a = this.attachment(socket);
      if (!a?.session || socket.readyState !== WebSocket.OPEN) {
        this.closePair(socket, 4002, "Not paired");
        return;
      }
      if (!(message instanceof ArrayBuffer) || message.byteLength === 0) {
        this.closePair(socket, 4002, "Binary frames required");
        return;
      }
      if (message.byteLength > MAX_FRAME) {
        this.closePair(socket, 4003, "Frame too large");
        return;
      }
      const now = Date.now();
      if (now - a.windowStart >= WINDOW_MS) {
        a.windowStart = now;
        a.frameCount = 0;
        a.byteCount = 0;
      }
      a.frameCount++;
      a.byteCount += message.byteLength;
      if (a.frameCount > MAX_WINDOW_FRAMES || a.byteCount > MAX_WINDOW_BYTES) {
        this.closePair(socket, 4004, "Frame rate exceeded");
        return;
      }
      const other = this.active(a.peer, a.role === "hub" ? "peer" : "hub");
      if (!other || this.attachment(other)?.session !== a.session) {
        this.closePair(socket, 4000, "Peer disconnected");
        return;
      }
      socket.serializeAttachment(a);
      // No inspection, buffering for offline peers, or persistent storage of application data.
      other.send(message);
    } catch {
      this.closePair(socket, 4005, "Connection lost");
    }
  }

  webSocketClose(socket: WebSocket): void {
    this.closePair(socket, 4000, "Peer disconnected");
  }

  webSocketError(socket: WebSocket): void {
    this.closePair(socket, 4000, "Peer disconnected");
  }

  private close(socket: WebSocket, code: number, reason: string): void {
    try { socket.close(code, reason); } catch { /* already closed */ }
  }

  private closePair(socket: WebSocket, code: number, reason: string): void {
    const a = this.attachment(socket);
    if (a?.session) {
      for (const other of this.ctx.getWebSockets(a.peer)) {
        if (other !== socket && this.attachment(other)?.session === a.session) this.close(other, code, reason);
      }
    }
    this.close(socket, code, reason);
  }
}

export default {
  async fetch(request: Request, env: Environment): Promise<Response> {
    try {
      const parsed = route(request);
      if (!parsed) return error(404);
      // Cloudflare supplies this address at its edge; the limit is a per-location abuse guard,
      // not a replacement for the per-space token and per-connection limits.
      const { success } = await env.REQUEST_LIMIT.limit({
        key: request.headers.get("CF-Connecting-IP") ?? "local",
      });
      if (!success) return error(429);
      const token = bearer(request);
      if (!token) return error(401);
      if (parsed.action === "create" && !(await bootstrapAllowed(token, env))) return error(401);
      return await env.SPACES.getByName(parsed.space).fetch(request);
    } catch {
      return error(503);
    }
  },
} satisfies ExportedHandler<Environment>;
