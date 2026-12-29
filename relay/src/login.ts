/** Sign-in for devices. Cloudflare Access guards /login and says who approves; nothing here sends email or keeps passwords. */
export type Access = { ACCESS_TEAM_DOMAIN?: string; ACCESS_AUD?: string };
export type Ask = { role: "hub" | "peer"; id: string; name: string; pub: string; hash: string };

const encoder = new TextEncoder();
const HEX32 = /^[a-f0-9]{32}$/;
const HEX64 = /^[a-f0-9]{64}$/;
const NAME = /^[A-Za-z0-9_][A-Za-z0-9_-]{0,63}$/;
// An X25519 public key in SPKI form, 44 bytes in base64url.
const PUBLIC_KEY = /^[A-Za-z0-9_-]{59}$/;
const KEYS_LIFETIME = 60 * 60_000;
const KEYS_RETRY = 30_000;

function decode(text: string): Uint8Array<ArrayBuffer> {
  return Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
}
function json(text: string): Record<string, unknown> {
  const value: unknown = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(decode(text)));
  if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("Not an object");
  return value as Record<string, unknown>;
}

/** What a device asks for. It holds only public values: a hash of its token and a public key. */
export function readAsk(text: string | null): Ask | undefined {
  if (!text || text.length > 1024) return;
  try {
    const v = json(text);
    if (Object.keys(v).length !== 5 || (v.role !== "hub" && v.role !== "peer")) return;
    const ok = (value: unknown, shape: RegExp): value is string => typeof value === "string" && shape.test(value);
    if (!ok(v.id, HEX32) || !ok(v.name, NAME) || !ok(v.pub, PUBLIC_KEY) || !ok(v.hash, HEX64)) return;
    return { role: v.role, id: v.id, name: v.name, pub: v.pub, hash: v.hash };
  } catch { return; }
}

type Key = JsonWebKey & { kid?: string };
let keys: { team: string; at: number; list: Key[] } | undefined;

async function signingKey(team: string, kid: string): Promise<Key | undefined> {
  const known = keys?.team === team ? keys : undefined;
  const found = known?.list.find((key) => key.kid === kid);
  const age = known ? Date.now() - known.at : Infinity;
  // Access rotates its keys, so an unknown one asks again, but not on every request.
  if (known && (found ? age < KEYS_LIFETIME : age < KEYS_RETRY)) return found;
  const response = await fetch(`${team}/cdn-cgi/access/certs`, { redirect: "manual" });
  if (!response.ok) throw new Error("No signing keys");
  const list = ((await response.json()) as { keys?: Key[] }).keys ?? [];
  keys = { team, at: Date.now(), list };
  return list.find((key) => key.kid === kid);
}

/** The email that signed in, or nothing. The signature is checked here too, so a missing Access rule opens nothing. */
export async function signedIn(request: Request, env: Access): Promise<string | undefined> {
  const team = env.ACCESS_TEAM_DOMAIN?.replace(/\/$/, "");
  const parts = (request.headers.get("cf-access-jwt-assertion") ?? "").split(".");
  if (!team || !env.ACCESS_AUD || parts.length !== 3) return;
  try {
    const [head, body, signature] = parts as [string, string, string];
    const { alg, kid } = json(head);
    if (alg !== "RS256" || typeof kid !== "string") return;
    const jwk = await signingKey(team, kid);
    if (!jwk) return;
    const algorithm = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" };
    const key = await crypto.subtle.importKey("jwk", { kty: jwk.kty, n: jwk.n, e: jwk.e }, algorithm, false, ["verify"]);
    if (!(await crypto.subtle.verify(algorithm, key, decode(signature), encoder.encode(`${head}.${body}`)))) return;
    const claims = json(body);
    const now = Date.now() / 1000;
    const audience = Array.isArray(claims.aud) ? claims.aud : [claims.aud];
    if (claims.iss !== team || !audience.includes(env.ACCESS_AUD)) return;
    if (typeof claims.exp !== "number" || claims.exp <= now) return;
    if (claims.nbf !== undefined && (typeof claims.nbf !== "number" || claims.nbf > now + 60)) return;
    // Service tokens have no email. Only a person can approve a device.
    return typeof claims.email === "string" && claims.email.includes("@") ? claims.email.toLowerCase() : undefined;
  } catch { return; }
}

const escape = (text: string) => text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export function page(status: number, title: string, lines: string[], ask?: string): Response {
  const form = ask ? `<form method="post" action="/login"><input type="hidden" name="r" value="${escape(ask)}"><button>Approve</button></form>` : "";
  return new Response(`<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>${escape(title)}</title><style>:root{color-scheme:light dark}body{font:16px/1.5 system-ui,sans-serif;max-width:30rem;margin:15vh auto;padding:0 1.25rem}
h1{font-size:1.4rem}button{font:inherit;font-weight:600;padding:.6rem 1.4rem;border:0;border-radius:.5rem;background:#b3202c;color:#fff}</style>
<h1>${escape(title)}</h1>${lines.map((line) => `<p>${escape(line)}</p>`).join("")}${form}</html>`, {
    status, headers: {
      "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store", "Referrer-Policy": "same-origin",
      "X-Content-Type-Options": "nosniff",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
    },
  });
}
