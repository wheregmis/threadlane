# One primary hub: spaces and projects inside it, workers around it

Status: implemented in phases 1 to 5, with the differences listed in §11.
The model is decided (§2.1, §9). Changes `Plan.md` principle 11, §1.3, §2.1, §3.1, §3.3,
§3.5, §3.6, §5.3, §5.9, §11.3 and invariants 17 and 18, the `threadlane-hub`
binary (`crates/threadlane-hub/src/main.rs`, `node.rs`, `config.rs`,
`remote_runner.rs`), the client's pairings (`threadlane-client`), the
desktop's local hubs (`crates/threadlane-desktop/src/local_hub.rs`) and the
updater. Each phase below lands on its own, leaves `forge test --workspace`,
clippy with `-D warnings` and `forge fmt --check` passing, and can ship
before the next one. No phase changes the wire protocol a remote client or
worker speaks, and an existing space keeps its data, its key and its
pairings throughout, unless you move it (§4.2).

## 1. Why

Today a space *is* a hub: one `threadlane-hub` process, one data directory,
one iroh key (Plan.md §2.1, "One hub per space"). To use Threadlane you have
to learn three nouns that mostly name the same thing, and manage them by
hand:

| What you meet | Where | What it really is |
|---|---|---|
| A **hub** you start | `threadlane-hub --data-dir ~/threadlane/work run` | The process of one space |
| A **hub** you pair | `threadlane hub add work ~/threadlane/work`, `threadlane hub join work tl1-…` | A pairing to that one space |
| A **space** | `-s work`, the sidebar, `[space] name` in `hub.toml` | The same process, by another name |
| A **worker** | `threadlane-hub --data-dir … worker-join` | Another data directory and process, for one space only |

Concretely, the split costs this:

- **Two binaries.** `install.sh` installs `threadlane` and `threadlane-hub`;
  the macOS app bundles both and copies the hub to
  `<client dir>/bin/threadlane-hub` (`local_hub::program`).
- **Hubs can live anywhere.** The CLI path puts a data directory wherever you
  point `--data-dir` (or `./.threadlane-dev/hub` by default). The desktop
  puts its own at `<client dir>/spaces/<name>`. Nothing lists the hubs on a
  computer; `local_hub::owned` only recognizes the app's own layout. Hubs
  can also be spread over several computers, each one a place work can
  stall.
- **Nothing supervises them.** No launchd or systemd unit exists. The
  desktop restarts its hubs when it launches (`local_hub::start_missing`);
  a CLI-started hub stays down after a reboot. Only SIGINT is handled.
- **N spaces on one computer are N of everything.** N processes, N embedded
  runners each with its own `[runner] max_parallel` and no machine-wide cap,
  N `caffeinate` processes, N iroh endpoints, N copies of the machine-level
  tables of `hub.toml` (`[runner]`, `[backends.*]`, `[iroh]`, `[log]`,
  `[power]`, `[github]`).
- **A worker serves one space.** `remote_runner::enroll` refuses a second
  pairing in a worker directory, so a laptop that helps Work and Personal
  runs two worker processes from two directories.
- **Updates are per space.** "Space settings → Check for updates" updates
  one hub. All of the app's hubs run the same `<client dir>/bin/threadlane-hub`,
  so updating one rewrites the file under the others, which then read as
  Behind or Ahead until the app restarts them.

What the split buys, and what this plan keeps: a space's data, key and
pairings share nothing with another space's (invariant 17), and a space's
failure doesn't stop another's. What it gives up is device separation: every
space now rests on the primary (§9).

## 2. The new model

### 2.1 Decision

**One primary machine runs the only hub. It holds every space. Every other
computer is a worker of the primary, or a client of it, or both.** Spaces
are no longer hosted on other computers, and cloud hosting is out of scope.
This is the shape of Noop (huacnlee/noop), which Plan.md already borrows
from: one always-on primary, and workers that claim tasks from it.

### 2.2 Vocabulary

Three nouns for users, one internal one:

| Term | Meaning |
|---|---|
| **Primary** | The one computer that runs Threadlane for you. Started with `threadlane hub start`. It holds every space and runs work itself. |
| **Worker** | Any other computer you add. It connects to the primary and runs tasks for the spaces you let it. |
| **Space** | Work, Personal, a client. The isolation boundary, as today: its own database, key and directory, on the primary. |
| **Project** | Inside a space, unchanged. |
| Hub (internal) | The process on the primary that hosts the spaces, runs the primary's own runner and serves clients and workers. Shown to users only as "Threadlane on this computer" and in `threadlane hub start`, `stop` and `status`. |

`Plan.md` §1.3 changes **Space** from "one hub and everything it holds" to
"one database, key and data directory on the primary", and **Hub** from "the
always-on node of one space" to "the service on the primary, hosting every
space". **Machine** keeps its meaning; a machine is now the primary or a
worker. **Membership** stays: a worker's place in one space.

### 2.3 What stays separate, what is shared

| Per space (unchanged) | Shared on the primary |
|---|---|
| Database (`hub.db`), schema, migrations | The process and its lock |
| Iroh key (`hub.key`) and endpoint | The primary's runner slot pool (`[runner] max_parallel`) |
| Admitted clients and workers | Machine config: backends' programs, `[log]`, `[power]`, `[github]` |
| `lanes/`, `workspaces/`, `imported-skills/` | One log file, one `caffeinate` |
| Local socket (`hub.sock`) | A control socket for the service itself |
| `[space]`, `[timing]`, `[runs]`, `[[remote_workers]]` | The update: one binary, one restart |
| Optional backend overrides (a separate Claude or Codex login per space, §9.3) | |

The process opens several databases, but each file is still opened by one
process only, so §18.1 ("one process per hub" for Turso) holds with "hub"
read as "space database". No code path reads two spaces' stores: each space
is its own `HubCore` over its own `HubDb`, and the service only starts, stops
and lists them. Invariant 17 becomes: *no space's stores contain data or
identifiers from another space, and no space connects to another space*. The
`two_hubs_on_one_computer_share_nothing` test (`node.rs:475`) becomes
`two_spaces_in_one_service_share_nothing` and keeps asserting disjoint file
trees.

Principle 11 changes from "each space is a separate hub" to "each space is a
separate database and key on the primary; spaces meet only in the client and
in logins you choose to share". Workers keep a separate membership per
space, so worktrees of different spaces never share a directory
(invariant 18 unchanged).

### 2.4 Data layout on the primary

```
$THREADLANE_HOME                    default: ~/.local/share/threadlane (Linux),
                                    ~/Library/Application Support/Threadlane (macOS)
  threadlane.toml                   machine config (the machine-level tables of today's hub.toml)
  spaces.toml                       the registry: [[space]] uid, name, path
  service.lock                      one service per computer
  service.sock                      control: list, create, adopt, import, export, remove spaces; status; update
  service.log
  spaces/<space-uid>/               exactly today's hub data directory:
    hub.db  hub.key  hub.sock  hub.lock  lanes/  workspaces/  imported-skills/
    space.toml                      the space-level tables of today's hub.toml
```

Each space directory stays byte-compatible with a hub data directory today,
so the registry can point at a directory anywhere on the primary: a new space
goes under `spaces/`, an adopted one stays where it is. Adopting in place
matters because git worktrees under `workspaces/` hold absolute paths, and
moving a directory breaks them until `git worktree repair` runs.

`hub.lock` stays per space, so an old `threadlane-hub` process and the new
service can never open the same database at once (the existing
`a_hub_directory_cannot_be_opened_twice` test covers it).

### 2.5 On a worker

```
$THREADLANE_HOME
  threadlane.toml                   the worker's runner slots and backends
  service.lock
  memberships/<membership-id>/      exactly today's worker data directory, one per space:
    worker.key  worker-hub.json  lanes/  workspaces/
```

A worker runs the same `threadlane hub run`, with no spaces of its own and
one membership per space it serves, all drawing from one slot pool. One key
per membership stays (§3.5, "one key per joining"), so the primary can't
link a worker's memberships in two spaces by identifier. `enroll` keeps
refusing a second space in one membership directory; the service makes a
new directory per membership.

The service refuses to hold both spaces and memberships at once: a computer
is the primary or a worker. That keeps the model to one primary, and a
worker never opens a space database.

### 2.6 Configuration

`hub.toml` splits in two. Loading keeps today's file working:

- `threadlane.toml` takes `[runner]`, `[backends.*]` (program), `[iroh]`
  (`enabled`, `local_discovery`), `[log]`, `[power]` and `[github]`.
- `space.toml` takes `[space]`, `[timing]`, `[runs]`, `[[remote_workers]]`,
  `[iroh] bind` (each space keeps its own endpoint, so a fixed port must stay
  per space), and optional `[backends.*]` overrides for `config_dir`, `home`
  and `model`. A per-space login is a feature (§5.3, §9.3), so it must not
  be lost by moving backends to the machine.
- A space directory with a `hub.toml` and no `space.toml` is read as today:
  its space-level tables apply to that space, and its machine-level tables
  are used only if `threadlane.toml` doesn't set them. Adopting (§4.1)
  writes `space.toml` and leaves `hub.toml` in place, renamed to
  `hub.toml.adopted`, so a downgrade can restore it.
- `HubConfig` keeps `deny_unknown_fields` for both files.

### 2.7 The service

One `Service` in `threadlane-hub` (the crate stays; the binary folds into
`threadlane`, §3) owns:

- on the primary, the registry and one `Hub` (today's `node.rs` type) per
  space, each started from its own directory and config; on a worker, one
  runner link per membership;
- one runner pool: the primary's embedded runners for every space, or a
  worker's memberships, draw slots from one `max_parallel`. This is the
  "optional machine-wide cap" of §5.3, now the default. Slots go round-robin
  across spaces with queued work, so one busy space can't starve another.
  `SetMaxParallel` (`handler.rs:1194`, rejected today) can then be served by
  the service;
- `service.sock`, for local clients and the desktop;
- signals: SIGINT and SIGTERM both stop every space gracefully, releasing
  leases (today SIGTERM skips that, which matters once launchd or systemd
  stops the service);
- isolation of failures: a space whose `Hub` or embedded runner fails is
  marked failed and restarted with backoff, and the other spaces keep
  running. Today `node.rs:297-317` stops the whole process when its runner
  exits, which was fine for one space.

`threadlane hub install` writes a launchd LaunchAgent or a systemd user
unit that runs `threadlane hub run` and restarts it on failure, so the
primary's spaces and a worker's memberships come back after a reboot without
the app. It runs only when you ask, from the CLI or from a button in the
app. On the primary, `[power] keep_awake` (on by default there) keeps one
`caffeinate` for the service, so the Mac doesn't idle-sleep while it holds
work (§9).

### 2.8 Trust for workers

Workers already carry `MachineTrust::Trusted` or `Guest`
(`threadlane-core/src/model.rs`, set in `remote_runner.rs`). This plan keeps
them and makes the choice visible when you add a worker:

- **Trusted** (the default for your own computers): claims any eligible task
  in the spaces it joined.
- **Guest**: receives only tasks you assign to it, gets no memory, and its
  results arrive with `external` trust (Plan.md §5.3, milestone 11). This is
  Noop's guest worker, for a shared or borrowed machine.

Per space, you also choose which workers may run its work: a worker joins
the spaces you tick, and only those (§5).

## 3. CLI

`threadlane` links the hub crate and gains two command groups. Every old
command keeps working for two releases as a hidden alias that prints the new
form once.

| New | Replaces | Where | Notes |
|---|---|---|---|
| `threadlane hub start` | `threadlane-hub --data-dir D run` (one per space) | Both | Starts the service in the background if it isn't running |
| `threadlane hub run` | | Both | The same, in the foreground, for launchd, systemd and tests |
| `threadlane hub stop`, `status` | `kill -INT` | Both | `status` lists the spaces or memberships, slots and version |
| `threadlane hub install`, `uninstall` | | Both | §2.7 |
| `threadlane hub check [--space S]` | `threadlane-hub --data-dir D check` | Primary | |
| `threadlane space new work` | `local_hub::start` writing `[space] name` | Primary | Creates `spaces/<uid>/` and starts it, with no restart |
| `threadlane space list` | `threadlane hub list` | Both | |
| `threadlane space adopt DIR` | `threadlane hub add NAME DIR` | Primary | Registers an existing hub data directory on the primary in place (§4.1) |
| `threadlane space export S` / `import FILE` | | Old computer / primary | Move a space onto the primary (§4.2) |
| `threadlane space invite [-s S]` | `threadlane pair-code` | Primary, or a paired client | An app join code for one space |
| `threadlane space join CODE [--name N]` | `threadlane hub join NAME CODE` | Client | The name defaults to the space's own name |
| `threadlane space forget S` | `threadlane hub remove NAME` | Client | Unpairs this client; the space is untouched |
| `threadlane space delete S` | | Primary | Asks you to type the name |
| `threadlane space clients`, `revoke` | `threadlane clients`, `revoke` | | |
| `threadlane worker list`, `pause`, `resume`, `remove` | `pause-worker`, `resume-worker` | | The workers of each space |
| `threadlane worker join CODE` | `threadlane-hub --data-dir D worker-join` | Worker | Adds memberships to this computer's service; no directory to choose |
| (automatic) | `threadlane-hub --data-dir D worker-run` | Worker | The service runs every membership |

On the primary, the CLI needs no pairing: it reads `service.sock` and talks
to each space over its `hub.sock`. The quick start becomes:

```sh
threadlane hub start
threadlane space new work
threadlane project add web --description "the website"
threadlane send -p web "What changed in the build yesterday?"
```

and on another computer:

```sh
threadlane worker join tlw2-…      # the code from "Add a worker" on the primary
```

`-s <space>` keeps working everywhere. With one space and none paired, it
can still be left out.

## 4. Migration

### 4.1 Hubs already on the primary

Nothing moves on disk, and no client or worker pairs again.

- **App-owned hubs** (`<client dir>/spaces/<name>`): on its first launch
  after phase 4, the desktop stops each of its running hubs as it does today
  (`local_hub::restart`, `kill -INT`, wait), adopts each directory into the
  registry in place, and starts the service. The client's
  `Reach::Socket { socket }` pairings point at the same `hub.sock`, so they
  keep working unchanged.
- **CLI-started hubs** (any directory): `threadlane space adopt DIR`. It
  refuses while `hub.lock` is held ("Stop the hub running in DIR first"),
  and the README's upgrade note says so.
- **Workers**: `threadlane worker adopt DIR` registers a worker directory as
  a membership in place. Its `worker.key` and `worker-hub.json` are
  unchanged, so the space still admits it.
- **Remote clients** paired over iroh keep working, because each space keeps
  its `hub.key` and therefore its endpoint id.

### 4.2 A space on a second computer moves to the primary

A space whose hub runs on another computer today (Work on an office box,
say) moves to the primary, and that computer becomes a worker of it. The
space keeps its key, so its clients and workers stay paired.

1. **Export** on the old computer: `threadlane space export work` (or the
   app's "Move this space to the primary…"). It stops the space's hub, then
   writes an archive holding a consistent copy of `hub.db`, `hub.key`,
   `space.toml` (or `hub.toml`) and `imported-skills/`. It leaves `lanes/`
   and `workspaces/`, whose worktrees hold absolute paths and may hold
   uncommitted work. The archive holds the space's key, so it is written
   with mode 0600 and the command says to delete it once imported.
2. **Import** on the primary: `threadlane space import work.tlspace`
   creates `spaces/<uid>/`, writes the files, registers and starts the
   space. It refuses a space whose uid or key is already registered.
3. **The old computer becomes a worker.** Import rewrites the old hub's
   own machine row (`is_hub`) into a worker with a pending enrollment, and
   adds a new `is_hub` row for the primary. The export step printed a
   one-time worker code for that pending enrollment; the old computer runs
   `threadlane worker join` with it (the app does this for you). Its new
   membership takes over the old row, so the tasks whose worktrees sit on
   it stay pinned there (worktree ownership wins over a project pin, as
   today), and the worker adopts the old `lanes/` and `workspaces/` in
   place as that membership's directories.
4. **Clients** reach the space by its key. On the same network, local
   discovery finds it at the primary's address with no action. A client
   paired by a fixed address shows the space as unreachable and offers
   "Pair again", using an app join code from the primary.

Leases of runs in flight are released when the old hub stops, as on any
hub restart, and their lanes resume on the primary or a worker from the last
checkpoint.

The same steps move every space off a computer, so several hubs spread over
several computers converge on one primary.

### 4.3 Space identity

Migration `0054_space_uid.sql` adds a stable `uid` to the `space` row. The
registry, the client's pairings, `desktop.json` (`selected_space`,
`last_projects`, `conversation_seen`) and draft identity
(`draft_store::identity`) move from the pairing name to that uid, so a space
can be renamed. The name shown comes from the space (`HubInfo.space`), no
longer from the pairing.

### 4.4 Client pairings

`hubs.toml` keeps its `[[hub]]` tables, read as before, each gaining an
optional `space_uid`, filled in on the next status read. A later release
renames the file to `spaces.toml` with `[[space]]` tables, reading the old
name as a fallback. `keys/<name>.key` keeps one key per paired space.

### 4.5 Downgrade

Until phase 5 removes the shim, every space directory is still a valid hub
data directory, but only for a release that knows its schema. The store
refuses a database whose schema is newer than its build ("database schema
version N is newer than this build"), and the uid and worker-trust columns
come in a new migration (`0054_primary_service.sql`). So an older release
does not open a space once the service has run it: going back means
restoring a backup of `hub.db` taken before the upgrade, or staying on this
release. An older release also reads only `hub.toml`, so for a space that
was adopted, rename `hub.toml.adopted` back to `hub.toml` as part of the
downgrade; otherwise the old hub starts without that space's settings. A
move (§4.2) is not undone by a downgrade; the space stays on the primary.

## 5. Pairing and iroh

The wire stays exactly as it is: one endpoint and key per space, the same
ALPNs (`threadlane/runner/1` and the client and join ALPNs), the same `tl1-`
and `tlw1-` codes underneath. The service runs one endpoint per space inside
one process. A client or worker can't tell that two spaces share a process,
which keeps §3.5 ("one key per joining") and invariant 17.

What changes for people is the flow:

- **Adding a worker.** "Add a worker" on the primary lists the spaces with a
  box for each, and a choice of Trusted or Guest (§2.8). The app issues one
  code (`tlw2-`) that bundles a `tlw1-` secret for each ticked space. The
  worker unbundles it and enrolls in each with its own new key, one
  membership each. Spaces you didn't tick never see it.
- **Adding an app on another computer.** "Invite an app" does the same with
  `tl1-` secrets (`tl2-`), so a laptop's app pairs with the ticked spaces in
  one step.
- **First start.** `print_first_join_code` (`node.rs:336`) prints one
  bundled app code for all the primary's spaces, as
  `threadlane space join <code>`.

If a bundled code is too long to paste comfortably (a `tl1-` code carries
the endpoint id, a secret and addresses), a later step adds a small endpoint
on the primary that serves only invitations: the code then carries that
endpoint and one secret, and the joining computer fetches the list of offered
spaces from it. That endpoint holds no space data and admits no one.

One endpoint for every space (space chosen per request) is possible but not
proposed: it would give every space the same public id, change every
message, and buy only fewer UDP ports.

## 6. Desktop

| Today | New |
|---|---|
| "Add space → Create a space": a folder per space, `local_hub::start` spawns `<client dir>/bin/threadlane-hub` | On the primary, "New space" asks for a name and calls `space new` on `service.sock`. No folder picker; "Use an existing local folder…" becomes "Adopt an existing hub folder…" |
| "Add space → Join a space" with an app join code and "Name on this computer" | On another computer, "Connect to your primary" takes a `tl1-` or `tl2-` code. Names come from the spaces |
| First run: "Start a space on this computer, or join a space you already use elsewhere." | "Make this computer your primary" or "Connect to your primary". The second offers "Also run tasks here" (worker) |
| `local_hub::start_missing` restarts each app-owned hub at launch | The app makes sure the service runs: if it isn't installed, it starts it once and offers "Keep Threadlane running in the background" (`hub install`) |
| "Space settings → Check for updates", per space | "Settings → Primary → Check for updates", once; one restart covers every space. Workers update with the app on their own computer |
| Space settings: "Hosted on", "Reached by", "Hub build" | "Hosted on" goes: every space is on the primary. "Reached by" and the build move to the Primary section |
| Machines: "This computer" merges spaces by `local_socket` and `is_hub`; "Worker in {space}" per space | Machines lists the primary once, then each worker once, with the spaces it serves, its trust and its slots |
| "Add worker" shows a `threadlane-hub --data-dir … worker-join` command per space | "Add a worker" shows one `threadlane worker join` code, with the spaces ticked |
| | Space settings on a computer that still hosts a hub: "Move this space to the primary…" (§4.2) |

`local_hub.rs` shrinks to: find or start the service, adopt old hubs once
(§4.1), and restart the service after an app update if it runs the app's
bundled binary. `reconcile_hubs` and `match_hub_builds` stop looping over
pairings, which also removes today's repeat starts when two pairings point at
one socket (`tests.rs:7523`).

## 7. Updates

- `threadlane-updater::Component::Hub` (`lib.rs:32`) targets the
  `threadlane` binary instead of `threadlane-hub`, and updates the CLI and
  the service together. After install, the service `exec`s itself with the
  same argv, as `main.rs:99-112` does today, and every space restarts once.
  This removes the shared-binary mismatch between spaces (§1).
- `HubApi::update_hub` stays per space on the wire. A request through any
  space updates the primary's service, and the reply says which other
  spaces restart.
- A worker updates its own service with its own app or `install.sh`; the
  primary shows a worker on another build in Machines, as it does today.
- The macOS bundle drops `Contents/MacOS/threadlane-hub` in phase 5; until
  then it ships the shim (§8, phase 2). `cli.rs` `hub_beside` uses a
  `threadlane-hub` beside the CLI as the mark of an old installer; that
  check changes to the shim's version string.
- `install.sh` installs `threadlane` (and the shim until phase 5), and if a
  service is running it prints "Restart Threadlane with:
  threadlane hub stop && threadlane hub start" in place of "Restart a running
  hub".

## 8. Phases

### Phase 1: the service, behind the old binary

- `Service` in `threadlane-hub`: registry, one `Hub` per space, one runner
  slot pool, `service.sock`, SIGTERM, failed-space restart.
- Config split with the compatible loading of §2.6.
- `threadlane-hub --data-dir D run` runs a service whose registry holds one
  space, `D`. Behavior for every existing setup is unchanged.
- Tests: `two_spaces_in_one_service_share_nothing`; a space opened by a
  legacy process can't be adopted until it stops; one space's runner
  failing restarts that space only; slots are shared and round-robin;
  `hub.toml` alone still loads; SIGTERM releases leases (a variant of
  `tests/exit/live.rs`).

### Phase 2: one binary

- `threadlane hub`, `threadlane space`, `threadlane worker` (§3).
- `threadlane-hub` becomes a shim that `exec`s `threadlane hub legacy` with
  its argv, so the old desktop, old scripts and the README's commands keep
  working. `install.sh` and the release still ship it.
- Old client commands become hidden aliases.
- Tests: the command table of §3; the shim maps each old subcommand
  (`run`, `check`, `worker-key`, `worker-join`, `worker-run`, `worker`).

### Phase 3: workers on the service

- `worker join` and `worker adopt`; the service runs every membership's
  link from `memberships/`, drawing from one slot pool. A service with
  spaces refuses memberships, and the reverse (§2.5).
- Trusted or Guest chosen when the worker is added (§2.8).
- Tests: one worker serving two spaces of the primary at its cap;
  `a_space_worker_runs_two_unpinned_projects_with_one_enrollment` still
  passes through the service; a guest claims only tasks assigned to it.

### Phase 4: desktop and identity

- §6, the one-time adoption of the app's hubs (§4.1), the space uid
  migration and the move of `desktop.json` and draft identity to it.
- Tests: adoption of `<client dir>/spaces/<name>` with a running hub;
  pairings by socket survive; one update restarts every space; Machines
  lists the primary once.

### Phase 5: moving spaces, invitations and cleanup

- `space export` and `space import`, the old hub becoming a worker, and the
  app's "Move this space to the primary…" (§4.2).
- `tlw2-` and `tl2-` bundled codes (§5).
- Remove the shim, the hidden aliases and `local_hub`'s per-space spawning
  two releases after phase 2.
- Update `Plan.md` (principle 11, §1.3, §2.1, §3.1, §3.3, §3.5, §3.6, §5.3,
  §5.9, §11.3, §13), the README's quick start, "Run a hub" and "Talk to it",
  and the tour.
- Tests: export, import and rejoin keep every task and decision, tasks with
  worktrees on the old computer stay pinned to it, and its clients keep
  their pairing by key; importing a space twice is refused.

## 9. The decision and what it costs

Considered: letting each space live on any computer (Work on an office box,
Personal on a laptop), with the app showing where each is hosted. Chosen
instead: one primary holds every space. It is the simplest model that still
keeps spaces apart, it is what most setups already look like (Plan.md §2.1,
"one is the primary and hosts every hub"), and it removes the "where does
this space live" question entirely.

Known costs, accepted:

- **The primary has to stay on.** While it sleeps or is off, every space
  pauses: nothing is placed, no timer fires, and leases are neither renewed
  nor expired (§5.9, now for all spaces at once). Workers keep their local
  work journaled and wait, as with Noop's primary. Mitigations: `hub
  install` so it comes back after a reboot, `[power] keep_awake` on the
  primary, and the app saying "Your primary is asleep" rather than showing
  each space as unreachable.
- **Reaching the primary from outside the local network.** Relays stay off
  (§3.5, stage 1), so the app and workers reach the primary only on the
  same network or at a direct address it can be dialed on. A private
  network that gives the primary a stable address works today through
  `[iroh] bind` and a fixed address. Anything else is future work: stage 2
  of §3.5 (your own relay), then a pushed address change. Not in this plan.
- **Every space's material rests on the primary.** Transcripts, checkpoints
  and memory of Work and Personal are on one computer, so Plan.md §3.6
  changes: device separation is gone, and isolation is per database and key.
  Choose the primary with that in mind; pair an app or add a worker only
  where a space's material may rest, as today.
- **One copy of every space.** The primary holds the only copy. The
  scheduled snapshot to another machine (Plan.md §3.2, §18.1) matters more
  now; it should send each space's snapshot to a trusted worker of that
  space. Tracked as follow-up work, not in this plan's phases.

## 10. Risks

- **Shared fate.** One process for every space means a crash stops all of
  them. Mitigated by restarting a failed space inside the service (§2.7) and
  by the service manager restarting the process. A panic in shared code
  (the runner pool, the control socket) still stops everything; keep that
  code small.
- **One update restarts every space.** Today you can update Work and leave
  Personal running. The update prompt says which spaces restart and lets
  you wait until none is running a task.
- **Two logins on one computer.** Moving backends to the machine must not
  merge a per-space Claude or Codex login (`config_dir`, `home`). The
  per-space overrides in `space.toml` keep them, and adoption and import
  carry them over.
- **Fairness.** A shared slot pool can let one space take every slot. Round
  robin across spaces with queued work, plus an optional per-space limit,
  bounds it.
- **Global logging.** `tracing` is one subscriber per process. Every line
  carries a `space` field, and `[log]` moves to the machine.
- **Adopting a running hub.** Refused while `hub.lock` is held, so the
  database is never opened twice.
- **Moving a space.** The export archive holds the space's key; it is
  written private and the command says to delete it after import. Export
  leaves the old folder in place, stopped and unregistered. To undo a move,
  first take the primary's copy away with `threadlane space remove work` on
  the primary, which stops it and deletes its folder, and only then run
  `threadlane space adopt DIR` on the old folder. The two copies share one
  key, so they must never run at the same time: each would answer as the
  same space with its own diverging database. Any work done on the
  primary's copy in between is lost by that step; export it again instead
  if it matters.

## 11. What was built, and how it differs

The phases landed as planned, with these differences:

- **No `service.sock` yet.** The service reads `spaces.toml` every two
  seconds and starts or stops spaces to match, so `space new`, `space
  delete`, `space adopt`, `space import` and `worker join` work by editing
  the registry. The CLI reaches each space at its own `hub.sock`, found
  through the registry, with no pairing. Updates and status go through each
  space's socket, as before.
- **The shim runs in process.** `threadlane-hub` calls the same code as
  `threadlane` rather than running it, and keeps printing `threadlane-hub
  <version> <commit>` for the desktop's build check. It gained a hidden
  `threadlane-hub service`, which the desktop uses to start the service with
  the hub program it already bundles.
- **One migration.** The space uid and the worker trust share
  `0054_primary_service.sql`. A registered space takes its registry uid the
  first time the service runs it; a space that already has one keeps it, so
  a moved space keeps its id. `HubInfo` reports it as `space_uid`.
- **Downgrade.** §4.5 was wrong that older hubs ignore the new column; it is
  corrected above.
- **Guest workers, narrowed.** A guest is only ever invited for one project,
  never for a whole space, and is recorded with trust `guest` on the invite
  and on its machine. Withholding memory from a guest and marking its
  results as external (§2.8) are not built yet.
- **Moving a space, narrowed.** `space export` (with the service stopped)
  writes `hub.db`, `hub.key`, `space.toml` or `hub.toml` and
  `imported-skills/` to a private archive and takes the space out of the old
  computer's registry; `space import` adds it on the primary and refuses a
  space whose key is already there. The old hub's machine row is not yet
  rewritten into a worker: the old computer joins the primary as a new
  worker with an ordinary code, and tasks whose worktrees stayed on it start
  again from their last checkpoint. The app's "Move this space to the
  primary…" is not built.
- **Bundled codes, CLI only.** `space invite` and `worker invite` take `-s`
  more than once and print one `tl2-` or `tlw2-` code: the single codes
  joined, not a small invitation endpoint. The desktop still issues one code
  per space.
- **Desktop, narrowed.** The app registers each space folder it made with
  the service where it is, starts the service, and restarts it (or moves an
  older per-space hub into it) when it is behind the app's build. Its
  pairings by socket keep working unchanged. `desktop.json` and drafts are
  still keyed by space name, and Machines is unchanged.
- **Not removed yet.** The shim, the hidden aliases and the desktop's
  handling of older per-space hubs stay, as phase 5 planned, until two
  releases after phase 2.
