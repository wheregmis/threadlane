# Threadlane Relay

An optional, blind transport for a local Threadlane hub and its enrolled devices. Each space has a SQLite-backed Cloudflare Durable Object; pair connections use hibernatable WebSockets. The existing hub remains responsible for projects, task ownership, approvals and execution. The relay does not run an agent.

## Development

Use Node.js 24 (LTS).

```sh
npm ci
npm run check
npm test
npm run build
```

Tests start an actual local Workers runtime, with disposable secrets, sockets and database state. They cover authenticated space creation, concurrent single-use claims, isolation, forwarding, close/reconnect, revocation and persisted metadata. Build is a deployment **dry run**. Neither command creates a Cloudflare resource.

For a local dev instance, generate a one-time bootstrap secret in a protected, ignored file:

```sh
umask 077
printf 'RELAY_BOOTSTRAP_TOKEN=%s\n' "$(openssl rand -hex 32)" > .dev.vars
npm run dev -- --local --ip 127.0.0.1
```

For real connections, use an HTTPS relay origin and an end-to-end encrypted Threadlane client. Plain HTTP is for loopback tests only.

## Self-host on Cloudflare

Deploy in your own Cloudflare account and protect space creation with a bootstrap token. The deployment provisions a Worker and a SQLite Durable Object class:

```sh
npm ci
npm run check
npm test
npm run build
npx wrangler deploy
npx wrangler secret put RELAY_BOOTSTRAP_TOKEN
```

Provide a cryptographically random 32-byte lowercase hex token at the interactive secret prompt. Space creation fails closed while that secret is absent or invalid. Do not put secrets in source code or URLs. Use your deployment's HTTPS origin in Threadlane. The bootstrap token is an operator credential for provisioning spaces, **not** an end-user signup or shared fleet credential. A managed public service will need its own account/provisioning layer; do not distribute the bootstrap token to customers.

## Wire contract, v1

Space and peer IDs are random 16-byte lowercase hex strings. Credentials are independent random 32-byte lowercase hex strings. Hashes are lowercase SHA-256 hex of those token strings (the UTF-8 bytes, not the decoded bytes). Every API request uses an `Authorization: Bearer TOKEN` header. JSON requests use `Content-Type: application/json`. Never put the bearer or the application encryption key in a query string.

| Request | Authorization | Body |
| --- | --- | --- |
| `POST /v1/spaces/:space` | Deployment bootstrap token | `{"ownerHash":"..."}` |
| `POST /v1/spaces/:space/peers/:peer` | Space owner token | `{"inviteHash":"..."}` |
| `POST /v1/spaces/:space/peers/:peer/claim` | Invitation token | `{"deviceHash":"..."}` |
| `DELETE /v1/spaces/:space/peers/:peer` | Space owner token | None |
| `GET /v1/spaces/:space/peers/:peer/ws?role=hub` | Space owner token | WebSocket upgrade |
| `GET /v1/spaces/:space/peers/:peer/ws?role=peer` | Claimed device token | WebSocket upgrade |

Create, invite and claim succeed with HTTP 201; revoke is idempotent and returns 204. Credentials never overwrite an existing owner or claimed device. An invitation expires after ten minutes and is consumed on its first successful claim. The device chooses a separate lasting credential. A space is limited to 32 enrolled or unexpired invited peers; expired invites are pruned on later enrollment. Revocation removes the peer authorization and disconnects both endpoints. Re-enroll with fresh IDs, credentials and encryption keys.

For each pair, exactly one hub and one peer WebSocket can be connected. Duplicate roles return 409. Once both are connected, each gets the single relay control text message `{"type":"ready"}`. Application frames are nonempty binary messages of at most 65,536 bytes. The relay forwards them unmodified only to the paired online endpoint; there is no offline message queue.

When an endpoint disconnects, the previous session is closed on both sides. Clients reconnect with backoff and establish a fresh authenticated encryption session before sending application data. WebSocket protocol ping/pong can detect dead connections without application text heartbeats. Relay application close codes: 4000 disconnected, 4001 revoked, 4002 invalid protocol, 4003 oversized frame, 4004 rate limit, 4005 internal connection failure.

HTTP admission is limited per source IP and Cloudflare location; each connected direction is limited to 4,096 frames and 128 MiB per ten-second window. These are abuse bounds, not guaranteed throughput or DDoS protection.

## Trust boundary

Durable state contains per-space owner and per-peer credential **hashes** and invitation expiry, never prompts, code, diffs, task messages, or encryption keys. WebSocket attachments contain routing/session/rate metadata and survive hibernation. Traffic logging and tracing are disabled in the Worker configuration; platform-level network metadata may still exist. The service sees the opaque binary envelopes and cannot verify their application encryption. End-to-end confidentiality, authentication of the paired endpoints, replay rejection and task deduplication depend on the Threadlane client and existing hub protocol; use that client, not an arbitrary plaintext WebSocket sender.

No production Cloudflare deployment or externally hosted availability test has been performed by the local test suite.
