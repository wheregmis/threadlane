# Threadlane relay client (first transport milestone)

Use a paired outbound WebSocket instead of an SSH connection between the hub and a worker. The current desktop hub remains authoritative; the worker still uses `--relay-stdio` with its usual named local checkouts and approvals. No agent credentials or project database are uploaded to the relay. No public SSH server is needed.

Install Node 20+ and this directory on both computers (`npm ci --omit=dev`), then set `THREADLANE_CLOUD_CLIENT` to the absolute path of `cli.mjs` for your hub (or install a local executable wrapper at `~/.local/bin/threadlane-relay` that runs this file using an absolute Node executable path, so the desktop app can find it without depending on your interactive shell PATH). Use the same current Threadlane build on both computers. The hub board upgrades to schema 38 and linked boards to protocol 38; old executables must not act on the new board. Back up the board before upgrading, and restore a backup matching the older app build if you need to downgrade. Worker ticket protocol is 38. `THREADLANE_RELAY_HOME` and `THREADLANE_CLOUD_DIR` select disposable/local settings; keep them private. Currently one main local board per client configuration is supported, and the relay worker runs in the foreground (run under your own user service for continuous availability).

## Pair by signing in

This needs a relay with [sign-in set up](../relay/README.md#sign-in-by-email).

1. On the hub, run `threadlane-relay login https://YOUR_RELAY`. It opens the relay's page, where you sign in and press Approve.
2. On the worker, run `threadlane-relay join https://YOUR_RELAY OfficeLinux` and approve it the same way. The page can be open on any computer.
3. On the hub, run `threadlane-relay devices`. Type the code that it shows into the worker. Go on only if the worker says that the codes match.
4. On the hub, run `threadlane-relay accept OfficeLinux`, then `threadlane machines relay OfficeLinux`. On the worker, run `threadlane-relay worker OfficeLinux`. Attach projects as in step 4 below.

Each device makes its own token and key pair. The relay passes on the public keys, and the code shows that it did not change them, so it still cannot read anything. `threadlane-relay revoke OfficeLinux` also removes a device that was not accepted yet. A sign-in in the browser ends by itself, and paired devices stay connected until you revoke them.

## Pair an iPhone

This needs a relay with [sign-in set up](../relay/README.md#sign-in-by-email) and Threadlane on a Mac.

1. In Threadlane on the Mac, open **Settings → General → iPhone**, type the address of your relay, press **Sign in** and approve the Mac on the page that opens. If the Mac already runs `threadlane-relay login`, it is signed in.
2. Press **Connect an iPhone**. This also turns on **Let a phone connect to this space**.
3. In Threadlane on the iPhone, press **Scan the code on your Mac** and point the camera at it.

The code is an invitation that works once and for ten minutes. It holds the key that both ends share, so it goes from the screen to the camera and never through the relay, and there is nothing to compare. Whoever scans it first gets the board, so do not share your screen meanwhile. Closing the dialog withdraws it. **Remove** beside an iPhone shuts it out.

The Mac app does this with its own helper (`mac.swift`), without Node.js. It keeps the way open while the window is open and the switch is on, and uses the same files as this command. Only the main space can have iPhones.

### Without a camera

This also needs this command on the Mac, signed in as in step 1 above.

1. In Threadlane on the Mac, turn on **Settings → General → Let a phone connect to this space**.
2. In the app on the iPhone, press **Sign in to your relay**, type the address of the relay, sign in and press Approve.
3. On the Mac, run `threadlane-relay devices` and type the code that it shows into the iPhone. If the codes differ, the iPhone stores nothing.
4. On the Mac, run `threadlane-relay phone iPhone-1a2b` with the name shown. The Mac app then keeps that iPhone connected too, so you can stop the command.

This command connects that iPhone to the phone switch of the main space at 127.0.0.1 and to nothing else: no other port, no shell. It works only while the switch is on and the window is open. The iPhone does not type the code of the switch, the command reads it on the Mac. In its place stands the key of that iPhone, which you compared in step 3 and which is kept in its Keychain. An iPhone cannot be used as a worker, nor a worker as an iPhone. `threadlane-relay revoke iPhone-1a2b` shuts it out.

## Pair by invitation

1. Deploy the Worker in `../relay` to your own Cloudflare account. Set a random 32-byte hex bootstrap secret with Wrangler secrets. Use HTTPS for any non-loopback endpoint. Do not commit the secret. Without sign-in, only a person with the deployment bootstrap secret can create spaces.
2. On the hub, run `threadlane-relay init https://YOUR_RELAY`, supplying the bootstrap secret via standard input (not argv). Then `threadlane-relay invite OfficeLinux`. Transfer the resulting `tl1.…` invitation privately to the worker. It is a **one-time, ten-minute secret**, including the endpoint encryption key: do not paste into public chat, issues, logs or shell history.
3. On the worker, run `threadlane-relay claim` and provide the invitation via standard input. Then `threadlane-relay worker OfficeLinux`. It starts only a fixed local Threadlane worker process after mutual authentication; it never executes a shell command from the relay. Install/sign in to agent CLIs independently, as before.
4. On the hub, `threadlane machines relay OfficeLinux` registers the pairing without attaching a project. To switch an existing SSH alias, finish/stop its active runs, forget only its local machine registration, then register the same paired identity and reattach the projects. This deliberately never silently replaces an existing SSH or shared-folder transport. In a local project run `threadlane machines relay-map OfficeLinux` to get its exact label and JSON mapping proof. On the worker, run `threadlane-relay map OfficeLinux /absolute/path/to/matching/checkout` and provide the proof (the last JSON line) via standard input. The worker validates repository origin or root commits and subdirectory before mapping. This is explicit, local mapping; no transfer/automatic clone of a private repo or guessed path. Attaching the label before the local checkout is mapped cannot start an agent there. Existing per-project machine defaults and role pins apply (`threadlane machines role MEMBER OfficeLinux`).
5. Use the board normally. `threadlane machines` and Machines show connection/agent status. A dropped connection reconnects, and the same existing ticket is retried, not a new task. `threadlane-relay revoke OfficeLinux` invalidates that device at the relay and closes its session. `threadlane machines forget OfficeLinux` removes the local registration once runs finish. Revocation itself does not cancel already-running jobs; stop them before revoking if required. Update binaries locally on relay workers rather than using SSH update.

Config files are created with owner-only permissions. Bootstrap and bearer tokens are not URLs. Relay authentication and end-to-end encryption use separate secrets; the Worker stores only access-token hashes and short-lived invite metadata. The two endpoints exchange fresh 32-byte challenges and ephemeral X25519 public keys, derive direction-specific keys with HKDF-SHA256 (space, peer and direction bound, invitation PSK + ephemeral shared secret), mutually confirm with AES-256-GCM, then send authenticated ordered chunks with a monotonically increasing 64-bit nonce counter under each fresh key. This gives session forward secrecy against later invitation-key compromise as well as replay rejection. No ciphertext or plaintext is stored in the relay. Lost connections discard the byte stream; existing Threadlane tickets/acknowledgements are the retry boundary. The relay can observe metadata and interrupt traffic, but cannot decrypt/inject valid data without the invitation key.

This milestone is CLI enrollment and transport, not a hosted account service, push notification service, or public production deployment. A paired iPhone can do what the window on the Mac lets a phone do, including starting agents; it has no narrower rights yet. Do not give a phone a worker pairing or owner token. The local hub must be running for scheduling/approvals, and a worker must be awake to execute. Existing SSH and local execution continue to work. Keep exact matching Threadlane versions on both ends. The local Worker can be used for development with HTTP loopback only.

### Endpoint protocol for future clients

After the relay's ready control message, send a 77-byte hello: role byte (1 hub, 2 peer), 32 random bytes, 44-byte DER SPKI X25519 ephemeral public key. Receive the opposite-role hello and compute X25519 shared secret. HKDF-SHA256 input is shared secret (32 bytes) concatenated with the decoded 32-byte invitation key. Salt is the complete hub hello followed by the complete peer hello. Info is UTF-8 `threadlane-relay-v1/<space-id>/<peer-id>/<sender-role>` (`hub` or `peer`). Derive 32 bytes per direction. Each direction uses a 12-byte AES-256-GCM nonce consisting of four zero bytes and an unsigned big-endian 64-bit counter starting at zero. Each binary frame is ciphertext followed by the 16-byte authentication tag, with the counter implied by sequence. The first frame in each direction authenticates an empty message; no application stream is opened until that proof verifies. Subsequent frames carry 1–65,520 plaintext bytes; do not reuse a session after any loss, reorder, invalid frame or disconnect.
