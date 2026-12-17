# One hub per machine: spaces and projects inside it

Status: proposed. Changes `Plan.md` §1.3, §2.1, §3.1, §3.3, §3.5, §5.3,
§11.3 and invariants 17 and 18, the `threadlane-hub` binary
(`crates/threadlane-hub/src/main.rs`, `node.rs`, `config.rs`,
`remote_runner.rs`), the client's pairings (`threadlane-client`), the
desktop's local hubs (`crates/threadlane-desktop/src/local_hub.rs`) and the
updater. Each phase below lands on its own, leaves `forge test --workspace`,
clippy with `-D warnings` and `forge fmt --check` passing, and can ship
before the next one. No phase changes the wire protocol a remote client or
worker speaks until phase 5, and an existing space keeps its data, its key
and its pairings throughout.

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
  computer; `local_hub::owned` only recognizes the app's own layout.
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

What the split buys, and what this plan keeps:

- A space's data, key and pairings share nothing with another space's
  (principle 11, invariant 17).
- A space can live on the computer its material belongs on, such as Work on
  a work computer (§3.6).
- A space that is down pauses only itself (§5.9).

## 2. The new model

### 2.1 Vocabulary

Three nouns for users, one internal one:

| Term | Meaning |
|---|---|
| **Machine** | A computer running Threadlane. It runs one **hub**: the Threadlane service, started with `threadlane hub start`. You never pick between hubs on one machine, because there is only one. |
| **Space** | Work, Personal, a client. The isolation boundary, as today. It lives on one machine, which keeps its database and key. Other machines can join it to run its work. |
| **Project** | Inside a space, unchanged. |
| Hub (internal) | The process on a machine that hosts its spaces, runs its runner and serves its clients. Shown to users only as "the Threadlane service" and in `threadlane hub start|stop|status`. |

`Plan.md` §1.3 changes **Space** from "one hub and everything it holds" to
"one database, key and data directory, hosted by one machine's hub", and
**Hub** from "the always-on node of one space" to "the service on a machine,
hosting that machine's spaces". **Membership** stays: one machine's place in
a space hosted elsewhere.

### 2.2 What stays separate, what is shared

| Per space (unchanged) | Per machine (new: shared by its spaces) |
|---|---|
| Database (`hub.db`), schema, migrations | The process and its lock |
| Iroh key (`hub.key`) and endpoint | The runner's slot pool (`[runner] max_parallel`) |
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

### 2.3 Data layout

```
$THREADLANE_HOME                    default: ~/.local/share/threadlane (Linux),
                                    ~/Library/Application Support/Threadlane (macOS)
  threadlane.toml                   machine config (the machine-level tables of today's hub.toml)
  spaces.toml                       the registry: [[space]] id, name, path
  service.lock                      one service per machine
  service.sock                      control: list, create, adopt, remove spaces; status; update
  service.log
  spaces/<space-id>/                exactly today's hub data directory:
    hub.db  hub.key  hub.sock  hub.lock  lanes/  workspaces/  imported-skills/
    space.toml                      the space-level tables of today's hub.toml
  memberships/<membership-id>/      exactly today's worker data directory, for a space hosted elsewhere:
    worker.key  worker-hub.json  lanes/  workspaces/
```

Each space directory stays byte-compatible with a hub data directory today,
so the registry can point at a directory anywhere: a new space goes under
`spaces/`, an adopted one stays where it is. Adopting in place matters
because git worktrees under `workspaces/` hold absolute paths, and moving a
directory breaks them until `git worktree repair` runs.

`hub.lock` stays per space, so an old `threadlane-hub` process and the new
service can never open the same database at once (the existing
`a_hub_directory_cannot_be_opened_twice` test covers it).

### 2.4 Configuration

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

### 2.5 The service

One `Service` in `threadlane-hub` (the crate stays; the binary folds into
`threadlane`, §3) owns:

- the registry, and one `Hub` (today's `node.rs` type) per space, each
  started from its own directory and config;
- one runner pool: the embedded runners of every local space and the links
  of every membership draw slots from one `max_parallel`. This is the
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

`threadlane hub install` writes a launchd LaunchAgent
(`~/Library/LaunchAgents/dev.threadlane.hub.plist`) or a systemd user unit
(`~/.config/systemd/user/threadlane-hub.service`) that runs
`threadlane hub run` and restarts it on failure, so the machine's spaces come
back after a reboot without the app. It runs only when you ask, from the CLI
or from a button in the app.

## 3. CLI

`threadlane` links the hub crate and gains two command groups. Every old
command keeps working for two releases as a hidden alias that prints the new
form once.

| New | Replaces | Notes |
|---|---|---|
| `threadlane hub start` | `threadlane-hub --data-dir D run` (one per space) | Starts the service in the background if it isn't running |
| `threadlane hub run` | | The same, in the foreground, for launchd, systemd and tests |
| `threadlane hub stop`, `status` | `kill -INT` | `status` lists the spaces, memberships, slots and version |
| `threadlane hub install`, `uninstall` | | §2.5 |
| `threadlane hub check [--space S]` | `threadlane-hub --data-dir D check` | |
| `threadlane space new work` | `local_hub::start` writing `[space] name` | Creates `spaces/<id>/` and starts it, with no restart |
| `threadlane space list` | `threadlane hub list` | Local and paired spaces, with the machine each lives on |
| `threadlane space adopt DIR` | `threadlane hub add NAME DIR` | Registers an existing hub data directory in place (§4.1) |
| `threadlane space invite [-s S]` | `threadlane pair-code` | An app join code for one space |
| `threadlane space join CODE [--name N]` | `threadlane hub join NAME CODE` | The name defaults to the space's own name |
| `threadlane space forget S` | `threadlane hub remove NAME` | Unpairs this client; the space is untouched |
| `threadlane space delete S` | | On the hosting machine only; asks you to type the name |
| `threadlane space clients`, `revoke` | `threadlane clients`, `revoke` | |
| `threadlane machine list` | | The machines of each space |
| `threadlane machine join CODE` | `threadlane-hub --data-dir D worker-join` | Adds a membership to this machine's service; no directory to choose |
| (automatic) | `threadlane-hub --data-dir D worker-run` | The service runs every membership |

On the machine that hosts a space, the CLI needs no pairing: it reads
`service.sock` and talks to each local space over its `hub.sock`. The quick
start becomes:

```sh
threadlane hub start
threadlane space new work
threadlane project add web --description "the website"
threadlane send -p web "What changed in the build yesterday?"
```

`-s <space>` keeps working everywhere. With one space on the machine and
none paired, it can still be left out.

## 4. Migration

### 4.1 Existing hubs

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
- **Workers**: `threadlane machine adopt DIR` registers a worker directory as
  a membership in place. Its `worker.key` and `worker-hub.json` are unchanged,
  so the hosting space still admits it.
- **Remote clients** paired over iroh keep working, because each space keeps
  its `hub.key` and therefore its endpoint id.
- **Space identity.** Migration `0054_space_uid.sql` adds a stable `uid` to
  the `space` row. The registry, the client's pairings, `desktop.json`
  (`selected_space`, `last_projects`, `conversation_seen`) and draft
  identity (`draft_store::identity`) move from the pairing name to that uid,
  so a space can be renamed. The name shown comes from the space
  (`HubInfo.space`), no longer from the pairing.

### 4.2 Client pairings

`hubs.toml` keeps its `[[hub]]` tables, read as before. Each gains optional
`space_uid` and `machine` (the hosting machine's name), filled in on the
next status read. A later release renames the file to `spaces.toml` with
`[[space]]` tables, reading the old name as a fallback. `keys/<name>.key`
keeps one key per paired space.

### 4.3 Downgrade

Until phase 5, every space directory is still a valid hub data directory. A
user who goes back to an older release stops the service, renames
`hub.toml.adopted` back, and runs `threadlane-hub --data-dir DIR run` as
before. The new `uid` column is ignored by older hubs.

## 5. Pairing and iroh

Phases 1 to 4 keep the wire exactly as it is: one endpoint and key per
space, the same ALPNs (`threadlane/runner/1` and the client and join ALPNs),
the same `tl1-` and `tlw1-` codes. The service runs one endpoint per local
space inside one process. A client or worker can't tell that two spaces
share a process, which keeps §3.5 ("one key per joining") and invariant 17.

What changes for people is the flow, not the protocol:

- **Inviting another computer.** "Invite a computer" on a machine shows its
  spaces with a box for each. You tick which ones to share, and the app
  issues one code (`tlm1-`) that bundles a `tl1-` secret for each ticked
  space. The joining client unbundles it and joins each space with its own
  new key, exactly as `join` does today. Spaces you didn't tick stay
  invisible to it.
- **Adding a worker** is the same with `tlw1-` secrets: "Add this computer as
  a worker" joins the machine's service to the ticked spaces, one membership
  each, all drawing from the joining machine's one slot pool.
- **First start.** `print_first_join_code` (`node.rs:336`) prints one bundled
  code for all the machine's spaces, as `threadlane space join <code>`.

If a bundled code is too long to paste comfortably (a `tl1-` code carries
the endpoint id, a secret and addresses), a later step adds a small
machine-level endpoint that serves only invitations: the code then carries
that endpoint and one secret, and the joining client fetches the list of
offered spaces from it. That endpoint holds no space data and admits no one.

One endpoint per machine for everything (space chosen per request) is
possible but not proposed: it would give every space on a machine the same
public id, change every message, and buy only fewer UDP ports.

## 6. Desktop

| Today | New |
|---|---|
| "Add space → Create a space": a folder per space, `local_hub::start` spawns `<client dir>/bin/threadlane-hub` | "New space" asks for a name and calls `space new` on `service.sock`. No folder picker; "Use an existing local folder…" becomes "Adopt an existing hub folder…" |
| "Add space → Join a space" with an app join code and "Name on this computer" | "Join a space" takes a `tl1-` or `tlm1-` code. The name defaults to the space's own |
| `local_hub::start_missing` restarts each app-owned hub at launch | The app makes sure the service runs: if it isn't installed, it starts it once and offers "Keep Threadlane running in the background" (`hub install`) |
| "Space settings → Check for updates", per space | "Machine settings → Check for updates", once per machine; one restart covers every space on it |
| Space settings: "Hosted on", "Reached by", "Hub build" | "Hosted on <machine>" stays; "Hub build" moves to the machine |
| Machines: "This computer" merges spaces by `local_socket` and `is_hub` | "This computer" is the service, listing its spaces and memberships; slots shown once for the machine |
| "Add worker" shows a `threadlane-hub --data-dir … worker-join` command per space | "Add a computer" shows one `threadlane machine join` code, with the spaces ticked |

`local_hub.rs` shrinks to: find or start the service, adopt old hubs once
(§4.1), and restart the service after an app update if it runs the app's
bundled binary. `reconcile_hubs` and `match_hub_builds` loop over machines,
not pairings, which also removes today's repeat starts when two pairings
point at one socket (`tests.rs:7523`).

## 7. Updates

- `threadlane-updater::Component::Hub` (`lib.rs:32`) targets the
  `threadlane` binary instead of `threadlane-hub`, and updates the CLI and
  the service together. After install, the service `exec`s itself with the
  same argv, as `main.rs:99-112` does today, and every space restarts once.
  This removes the shared-binary mismatch between spaces (§1).
- `HubApi::update_hub` stays per space on the wire (a remote space's client
  reaches only that space). A request from any space on a machine updates
  that machine's service, and the reply says which other spaces restart.
- The macOS bundle drops `Contents/MacOS/threadlane-hub` in phase 5; until
  then it ships the shim (§8, phase 2). `cli.rs` `hub_beside` uses a
  `threadlane-hub` beside the CLI as the mark of an old installer; that
  check changes to the shim's version string.
- `install.sh` installs `threadlane` (and the shim until phase 5), and if a
  service is running it prints "Restart the Threadlane service with:
  threadlane hub stop && threadlane hub start" in place of "Restart a running
  hub".

## 8. Phases

### Phase 1: the service, behind the old binary

- `Service` in `threadlane-hub`: registry, one `Hub` per space, one runner
  slot pool, `service.sock`, SIGTERM, failed-space restart.
- Config split with the compatible loading of §2.4.
- `threadlane-hub --data-dir D run` runs a service whose registry holds one
  space, `D`. Behavior for every existing setup is unchanged.
- Tests: `two_spaces_in_one_service_share_nothing`; a space opened by a
  legacy process can't be adopted until it stops; one space's runner
  failing restarts that space only; slots are shared and round-robin;
  `hub.toml` alone still loads; SIGTERM releases leases (a variant of
  `tests/exit/live.rs`).

### Phase 2: one binary

- `threadlane hub`, `threadlane space`, `threadlane machine` (§3).
- `threadlane-hub` becomes a shim that `exec`s `threadlane hub legacy` with
  its argv, so the old desktop, old scripts and the README's commands keep
  working. `install.sh` and the release still ship it.
- Old client commands become hidden aliases.
- Tests: the command table of §3; the shim maps each old subcommand
  (`run`, `check`, `worker-key`, `worker-join`, `worker-run`, `worker`).

### Phase 3: memberships and the machine-wide pool

- `machine join` and `machine adopt`; the service runs every membership's
  link from `memberships/`, drawing from the same slot pool.
- `enroll` keeps refusing a second hub in one membership directory, but the
  service creates a new directory per membership itself.
- Tests: one service serving two local spaces and one remote membership at
  the cap; `a_space_worker_runs_two_unpinned_projects_with_one_enrollment`
  still passes through the service.

### Phase 4: desktop

- §6, plus the one-time adoption of the app's hubs (§4.1).
- Space uid migration and the move of `desktop.json` and draft identity to
  it.
- Tests: adoption of `<client dir>/spaces/<name>` with a running hub;
  pairings by socket survive; one update restarts every local space;
  "This computer" lists the service once.

### Phase 5: invitations and cleanup

- `tlm1-` bundled codes for clients and workers (§5).
- Remove the shim, the hidden aliases and `local_hub`'s per-space spawning
  two releases after phase 2.
- Update `Plan.md` (§1.3, §2.1, §3.1, §3.3, §3.5, §5.3, §11.3, §13), the
  README's quick start, "Run a hub" and "Talk to it", and the tour.

## 9. Open decision: can a space live on another machine?

Example: Work hosted on an office computer, Personal on a laptop, and the
laptop's app showing both.

**Option A: yes (recommended).** Each space lives on one machine, any
machine. A client pairs with spaces wherever they live, as today.

- Keeps the reason spaces exist: work transcripts, checkpoints and memory
  rest on the work computer and nowhere else (§3.6).
- No change on the wire, and every existing two-computer setup keeps
  working as it is.
- Cost: "Machines" stays a visible idea, and a space shows "Hosted on
  <machine>". Moving a space between machines is still "move its
  directory, adopt it there".

**Option B: no.** One machine is home to every space; other computers are
only clients or workers.

- Simplest story: one Threadlane, one place, nothing to choose.
- Cost: work material rests wherever that one machine is. A user with an
  office computer must pick which machine holds everything, or keep
  running two setups. Existing setups with spaces on two computers would
  need to move one, including its worktrees.

Recommendation: **A, with B as the default experience.** New spaces are
created on this machine, the app shows "Hosted on" only once you have spaces
on more than one machine, and joining a space on another machine is the same
"Join a space" flow. Most users then never see a second machine, and nobody
who needs one loses it.

## 10. Risks

- **Shared fate.** One process for every space means a crash stops all of
  them. Mitigated by restarting a failed space inside the service (§2.5) and
  by the service manager restarting the process. A panic in shared code
  (the runner pool, the control socket) still stops everything; keep that
  code small.
- **One update restarts every space.** Today you can update Work and leave
  Personal running. The update prompt says which spaces restart and lets
  you wait until none is running a task.
- **Two logins on one machine.** Moving backends to the machine must not
  merge a per-space Claude or Codex login (`config_dir`, `home`). The
  per-space overrides in `space.toml` keep them, and adoption copies them
  there.
- **Fairness.** A shared slot pool can let one space take every slot. Round
  robin across spaces with queued work, plus an optional per-space limit,
  bounds it.
- **Global logging.** `tracing` is one subscriber per process. Every line
  carries a `space` field, and `[log]` moves to the machine.
- **Adopting a running hub.** Refused while `hub.lock` is held, so the
  database is never opened twice.
