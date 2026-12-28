<p align="center">
  <img src="crates/threadlane-desktop/resources/logo.png" width="72" alt="">
</p>

<h1 align="center">Threadlane</h1>

## Developing Threadlane in Blood

Run `make run` with [Blood 0.0.25](https://github.com/anomalyco/blood/releases/tag/v0.0.25) installed. Use `make test` for the Blood tests and `make build` for the native binary. See [the Blood app](blood/README.md) for setup and local data.

The Blood desktop dispatches tasks over SSH, resumes native agent sessions and routes approvals to the Inbox. [Set up a remote machine without a shared folder](blood/README.md#run-over-ssh). See [worker setup and permission coverage](blood/README.md). The release instructions and network relay below describe the Rust version during migration.


<p align="center">
  <b>Your coding agents. Your machines. You approve what ships.</b><br>
  Run Claude Code, Codex, Antigravity and OpenCode as a team, on the Macs and Linux boxes you already own.
</p>

<p align="center">
  <a href="https://github.com/wheregmis/threadlane/releases/latest"><img src="https://img.shields.io/github/v/release/wheregmis/threadlane?label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20(Apple%20Silicon)%20%7C%20Linux-informational" alt="Platforms">
  <a href="https://youtu.be/sXy2axMrHas"><img src="https://img.shields.io/badge/watch-2½%20min%20tour-red?logo=youtube" alt="Watch the tour"></a>
</p>

<p align="center">
  <img src="docs/images/board-flow.gif" width="900" alt="A project's task board: tasks move from queued to running to done, then the dependency graph">
</p>

You message a project's **lead** agent in plain words. A **hub** queues the work, **runners** on your machines carry it out with the agent CLIs you already use, each task in its own git worktree, and nothing is pushed, merged or released until you say yes. A desktop app and the `threadlane` CLI show what needs you, what runs and what finished, across every machine.

<p align="center">
  <a href="https://youtu.be/sXy2axMrHas"><img src="https://img.youtube.com/vi/sXy2axMrHas/maxresdefault.jpg" width="640" alt="Watch the 2½-minute tour on YouTube"></a><br>
  <sub>▶ The full tour: spaces, the lead, repositories, the board, decisions, routines, memory, dreaming and machines</sub>
</p>

## Why Threadlane

- **Your hardware, your logins.** Runners use the `claude`, `codex`, `agy` and `opencode2` you already have, on your accounts. When one account hits its usage limit, work falls back to the next backend or waits and tells you when.
- **A team, not a chat.** A lead plans and delegates to agents with roles (Engineer, Reviewer, Chief of Staff, …). You choose how much each may do on its own, from *Off* to *Autonomous*, under a ceiling per project.
- **You approve what ships.** Agents can't push. Publishing a branch, opening a pull request, merging or releasing becomes a decision card you answer with one key.
- **Real projects, many repositories.** A project can span several repositories; a task gets its own worktree and branch in each one it touches.
- **Memory that survives.** Instructions, notes and task progress live on the hub, versioned, and follow the work to any machine. Nightly **dreaming** tidies memory and turns repeated choices into learnings that cite their sources.
- **Private by construction.** Each space (Work, Personal, a client) is its own hub with its own data. Pairing is peer-to-peer over iroh: no relay, no outside lookup.

## A look around

<table>
  <tr>
    <td width="50%"><img src="docs/images/decision.gif" alt="Approving a pull request from a decision card"><br><b>Decisions.</b> Anything hard to undo waits for you. Press <kbd>1</kbd> to approve.</td>
    <td width="50%"><img src="docs/images/chat.png" alt="Conversation with a project's lead"><br><b>The lead.</b> Ask in plain words; it plans, splits the work into tasks and hands them out.</td>
  </tr>
  <tr>
    <td><img src="docs/images/repos.png" alt="A project with three repositories and a task's branches"><br><b>Many repositories.</b> One task, its own branch in each repository it touches.</td>
    <td><img src="docs/images/graph.png" alt="Task dependency graph"><br><b>Board and graph.</b> See what runs, what waits on you, and which tasks wait on which.</td>
  </tr>
  <tr>
    <td><img src="docs/images/team.png" alt="Agents and their autonomy modes"><br><b>Your team.</b> Per-agent modes and exactly what each may do without asking.</td>
    <td><img src="docs/images/routines.png" alt="Routines and GitHub events"><br><b>Routines and GitHub.</b> Scheduled wake-ups; checks, reviews and comments routed to the right task.</td>
  </tr>
  <tr>
    <td><img src="docs/images/memory.png" alt="Project memory files and history"><br><b>Memory.</b> Versioned files on the hub, with history and revert.</td>
    <td><img src="docs/images/dreaming.gif" alt="A nightly dream curating memory"><br><b>Dreaming.</b> A nightly pass that merges duplicates and clears stale notes.</td>
  </tr>
  <tr>
    <td><img src="docs/images/learnings.png" alt="Learned preferences and procedures"><br><b>Learnings.</b> Preferences after three consistent choices; procedures from fixes that worked.</td>
    <td><img src="docs/images/machines.png" alt="Machines, run slots and model accounts"><br><b>Machines.</b> One pool of run slots across your computers, with backend fallback.</td>
  </tr>
  <tr>
    <td><img src="docs/images/spaces.png" alt="Three spaces, each its own hub"><br><b>Spaces.</b> Work, personal and client work never share a hub.</td>
    <td><img src="docs/images/inbox.png" alt="Inbox across all spaces"><br><b>Inbox.</b> What needs you, across every space, in one place.</td>
  </tr>
</table>

<sub>Images are rendered from the tour video and show example data.</sub>

## Install and update

macOS (Apple Silicon) and Linux (x86_64, aarch64):

```sh
curl -fsSL https://raw.githubusercontent.com/wheregmis/threadlane/main/install.sh | sh
```

This installs `threadlane` (and `threadlane-hub`, kept for older scripts) to `~/.local/bin` (plus `threadlane-desktop` on Linux, and `Threadlane.app` to `~/Applications` on macOS). Run the same command again to update to the latest release; your hub data and client config are kept. For a specific version, add `-s -- 0.1.55` after `sh`. Downloads are checked against the release's `SHA256SUMS`. Set `THREADLANE_BIN_DIR` or `THREADLANE_APP_DIR` to install elsewhere.

You also need at least one agent CLI installed and logged in (`claude`, `codex`, `agy` or `opencode2`), and `gh` logged in for tasks that work in repositories.

## Quick start

```sh
threadlane space new work                           # a space on this computer
threadlane hub start                                # run Threadlane in the background
threadlane project add web --description "the website"
threadlane send -p web "What changed in the build yesterday?"
```

This computer is your primary: one Threadlane service runs every space on it,
and the `threadlane` command reaches them with no pairing. Then open
Threadlane from `~/Applications` (macOS) or run `threadlane-desktop`. Other
computers join as apps with `threadlane space invite` and `threadlane space
join`, or as workers with `threadlane worker invite` and `threadlane worker
join`; see below.

## Reference

`Plan.md` is the system design.

## Crates

| Crate | Holds |
|---|---|
| `threadlane-core` | Types and interfaces shared by every crate. No I/O |
| `threadlane-store` | `HubDb`: every store of a hub, on Turso |
| `threadlane-testkit` | `FakeClock`, `ScriptedBackend`, `CrashPlan`, in-memory fakes |
| `threadlane-mcp` | `McpServer`: serves a run's tools to a backend over loopback HTTP |
| `threadlane-backend-claude` | `ClaudeBackend`: drives `claude -p` |
| `threadlane-backend-antigravity` | Drives Google Antigravity CLI (`agy`) |
| `threadlane-backend-opencode` | Drives the OpenCode 2 CLI (`opencode2`) |
| `threadlane-backend-codex` | `CodexBackend`: drives `codex exec --json` |
| `threadlane-transport-local` | `LocalClient` and `serve`: the client interface over a Unix socket |
| `threadlane-transport-iroh` | `IrohClient`, `serve`, join codes: the client interface over iroh |
| `threadlane-client` | The client core and the `threadlane` command-line client |
| `threadlane-runner` | `Runner`: claims lanes from a hub and executes their runs |
| `threadlane-hub` | `HubCore` and the `threadlane-hub` binary, with an embedded runner |

## Build and test

Builds, checks, tests and releases use [Forge](https://forge.prismsdk.dev),
which wraps Cargo with its own code generator and a shared build store.
Install it once with `scripts/install-forge.sh` (it also installs Rust
1.100.1, the toolchain Forge's backend links against, which
`rust-toolchain.toml` pins for the repository) and type `forge`
wherever you would type `cargo`:

```sh
forge build --workspace
forge test --workspace
forge clippy --workspace --all-targets -- -D warnings
forge fmt --all -- --check
```

Without Forge, `scripts/forge.sh` runs the same command with Cargo (it drops
Forge-only flags such as `--llvm` and `--fast`), and plain `cargo` works as
before. CI and the release workflow run through `scripts/forge.sh`, so a
failed Forge install falls back to Cargo with a warning instead of failing.
GitHub CI runs only `fmt --check` and clippy (`-D warnings`); it does not run
the test suite, which is too slow there. Run the tests locally with
`forge test --workspace` or `cargo test --workspace` (on the maintainer's
machine, `rtk proxy mbx test --workspace`) before you open a pull request.
`forge test --fast` runs each test in its own process, in parallel, but it
skips doctests and ran this workspace's suite slower than `forge test` when
CI still ran tests.

`forge test` runs nothing that calls a model. The milestone 1 exit tests are
in `crates/threadlane-hub/tests/exit/` and run the real hub and runner on an
in-memory database, a fake clock, and a scripted backend.

### Hotpath benchmarks

Run either fixed workload locally with allocation and timing measurements.
These stay on Cargo so their numbers compare with the baselines on main:

```sh
HOTPATH_METRICS_SERVER_OFF=1 cargo run --locked --release -p threadlane-benchmarks --bin run_protocol --features hotpath,hotpath-alloc
HOTPATH_METRICS_SERVER_OFF=1 cargo run --locked --release -p threadlane-benchmarks --bin session_reads --features hotpath,hotpath-alloc
```

The suites measure run assignment JSON encoding and decoding, and reads from a
1,000-entry in-memory run journal. CI adds Callgrind instruction counts. Pushes
to main establish baselines, and pull requests produce reports for the Hotpath relay.

### Releases

Use Conventional Commit titles for squash merges. Release Please maintains a
release PR on main. Merging it tags the workspace and attaches the desktop app,
CLI and hub for Apple Silicon and Linux (x86_64 and aarch64), with SHA-256 checksums.
Forge's own backend compiles the shipped binaries. If a release build breaks
under it, set `FORGE_CODEGEN: --llvm` in `.github/workflows/release.yml` to
generate code with LLVM, as Cargo does.

Use **App settings → Check for updates** to update the desktop app. In a
paired space, use **Space settings → Check for updates** to update its hub,
including hubs reached over the network. Updating a hub stops its active runs
and briefly disconnects clients while it restarts.

The one-line installer above sets up an updater-enabled release. The
app and hub need write access to their installation directory. Releases sign
the update manifest with the existing Cargo Packager signing key so both
components can verify the package before replacing anything.

## Run a hub

```sh
threadlane space new work        # and as many more as you like: personal, …
threadlane hub start             # or `threadlane hub run` in the foreground
threadlane hub status            # the service and each space
threadlane hub install           # start it at login (launchd or systemd)
threadlane hub stop
```

One service per computer runs every space, in one process with one log
(`service.log`) and one pool of run slots shared by all of them. Its home is
`$THREADLANE_HOME`, else `~/Library/Application Support/Threadlane` on macOS
and `$XDG_DATA_HOME/threadlane` or `~/.local/share/threadlane` elsewhere. It
holds `threadlane.toml` (settings for the whole computer), `spaces.toml` (the
list of spaces) and `spaces/<id>/`, one folder per space with its `hub.db`,
the socket `hub.sock`, its iroh key `hub.key` (readable only by you),
`space.toml` (the space's own settings, which override the computer's) and
`lanes/`. A space made while the service runs starts within seconds. Each
space runs your messages through the selected CLI (`claude`, `codex`, `agy`,
or `opencode2`), using the first of its agent's backends (by default Claude,
then Codex) that is installed, logged in, and not at its usage limit.
`threadlane hub check` checks each database while the service is stopped.

A hub folder from an older release becomes a space with `threadlane space
adopt DIR` (it stays where it is). `threadlane-hub --data-dir DIR run` still
works for scripts and runs that one folder alone. To move a space from
another computer onto this one, run `threadlane space export work` there
(with Threadlane stopped) and `threadlane space import work.tlspace` here;
the archive holds the space's key, so delete it once it is imported.

Set a machine’s shared task limit in **Machines → Run slots**, or run
`threadlane at-once <machine-id> <slots>`. Agents can keep creating tasks while
all slots are occupied. The next eligible task starts when a slot opens.

An optional `hub.toml` in the data directory configures it. Every table and
key is optional; unknown keys are errors. For example:

```toml
[space]
name = "Work"
# reviewer = "Reviewer"  # reviews every finished task before it is done; left out, a project's agent of role "reviewer" does

[runner]
max_parallel = 2      # shared slots on this machine across agents and projects; excess work stays queued
debounce_secs = 2     # wait after a message so several get one reply

[backends.claude]
program = "claude"    # path or name on PATH
# config_dir = "/Users/me/.claude-work"   # a separate Claude login
model = "haiku"       # when the agent names no model; unset means Claude's default

[backends.codex]
program = "codex"     # path or name on PATH
# home = "/Users/me/.codex-work"         # CODEX_HOME, a separate Codex login
# model = "..."       # unset means Codex's default

[backends.antigravity]
program = "agy"
# model = "..."       # use a slug from agy models

[backends.opencode]
# program = "opencode2"  # OpenCode 2 or later; unset uses opencode2, or opencode if only that is installed
# model = "..."       # provider/model, as opencode models lists it

[timing]
session_max_age_secs = 86400   # a session older than this is closed and a fresh one started

[github]
gh = "gh"             # the gh the GitHub source and the runner run; path or name on PATH
```

A task's worktrees are removed once it has ended, unless one holds
uncommitted changes or commits on no remote branch; its branch stays. Kept
worktrees are checked again every `worktree_cleanup_days` (under `[runs]`,
three by default), and `0` keeps them all. To keep ended tasks' worktrees
around for a while to look at, set `worktree_retention_days` (`0` by default:
removed at the next sweep). Task pruning by age or count also waits out the
retention for a task with repositories, since pruning removes its worktrees.
Neither ever removes a worktree with uncommitted changes (untracked files
included) or a commit on no remote branch: it is kept, and you get one notice
naming the task and why. A pruned task's kept worktrees stay until you delete
them yourself.

When the disk holding the worktrees has less than `low_disk_space_mb` free
(5120 by default, `0` never checks), you get one notice, ended tasks'
worktrees are removed without waiting for their retention, and you get
another notice once space is back. A run whose setup fails for lack of space
says "the disk is full" first, apart from other setup errors.

`[log]`, the rest of `[timing]`, and `[runs]` are described in
`crates/threadlane-hub/src/config.rs`.

## Talk to it

```sh
cargo install --path crates/threadlane-client   # or: cargo run -p threadlane-client --
threadlane status
threadlane send -s work "What changed in the build yesterday?"
threadlane feed --follow
```

On the primary, every space of the service is reachable at once. From another
computer on the same network, pair over iroh. A code works once, for ten
minutes, and the new client makes a key of its own for each space:

```sh
threadlane space invite -s work -s personal   # on the primary: one tl2- code for both
threadlane space join tl2-…                   # on the other computer
threadlane space clients -s work              # the keys a space has admitted
threadlane space revoke -s work client-2      # cut one off at once
```

Every other command works the same over either pairing; over iroh, `feed
--follow` is pushed by the hub. The `[iroh]` table of `hub.toml` takes
`enabled`, `local_discovery` (both on by default), and `bind` (for example
`"0.0.0.0:7720"`; by default a free port, which local discovery lets clients
follow). `THREADLANE_LOCAL_DISCOVERY=off` turns discovery off in the client.
No relay and no outside lookup is used, so client and hub must share a
network.

Use `threadlane feed --follow --peek` to watch new items without moving the
saved feed position. Add `--from-start` to review earlier items as well.

`send` waits for the reply (up to `--timeout`, 120 s by default) unless given
`--no-wait`. `-s <space>` picks a hub when several are paired and `-p
<project>` a project (General by default). The client keeps its pairings in
`$THREADLANE_CLIENT_DIR`, else `<config dir>/threadlane`.

Projects, agents, and their modes:

```sh
threadlane project add web --description "the website"   # gets the lead at once
threadlane agents
threadlane agent add Reviewer --role reviewer --instructions "Review every change."
threadlane bindings -p web
threadlane mode Lead off -p web   # off, on_request, assisted, autonomous
```

**Upgrading an existing hub.** Earlier versions saved the default Lead as Claude-only.
To let that Lead fall back to Codex when Claude is unavailable, run
`threadlane agent edit Lead --backend claude,codex`. Use its current name if
you renamed it. Set `--backend codex` for a Codex-only Lead. Upgrades preserve
saved backend preferences because older hubs stored defaults and explicit choices identically.

To use Antigravity, sign in with `agy` on the runner machine, then select it
with `threadlane agent edit Lead --backend antigravity`. The runner needs `sh`
and `curl` on its PATH for Threadlane tool calls. Antigravity accepts text
input. Image attachments require another backend. Threadlane enforces the wall-time
limit for Antigravity runs. The CLI has no model-turn limit flag.

To use OpenCode, install OpenCode 2 on the runner machine and connect a provider
with `opencode2 auth` (`opencode auth` where OpenCode 2 is installed as `opencode`), then select it with `threadlane agent edit Lead --backend opencode`.
Each run starts its own private OpenCode server (`--standalone`), so the background
service is not needed. OpenCode has no listed skills or model-turn limit yet;
Threadlane enforces the wall-time limit. Its JSON output does not say when a
session compacts, so Threadlane cannot stop a run that keeps compacting
without progress before that limit (docs/opencode-compaction.md).

Starter agents (docs/agent-templates.md) come compiled into the hub: Chief of
Staff, Engineer, Fullstack Developer, Backend Developer, Frontend Developer,
Reviewer, Reporter and Architect. Adding one creates an
ordinary agent whose instructions you can edit; later changes to a template do
not touch agents already made from it. `--role`, `--instructions` and
`--backend` replace the template's values when given.

```sh
threadlane agent templates
threadlane agent add --template chief-of-staff --name Tudi
threadlane mode Tudi on_request -p web
threadlane agent add --template frontend-developer
threadlane mode "Frontend Developer" on_request -p web
```

### Assign a task to the project team

In a project with an enabled lead and at least one specialist, choose **Tasks → New task → Assign to → Project team**. The lead owns one coordination task, delegates child tasks using the current project roster, and receives child results back in the parent timeline. It waits for open children instead of marking the parent complete. If the project has an independent Reviewer, implementation children use that existing review path; the parent records the coordination summary, not a second review. Publication still follows the configured approval rules.

### Agent skills

In **Agents**, open **New agent** or edit an existing profile. Each provider's skills menu lists skills on the paired hub. Check a name to bind it, or uncheck it to remove it. An existing binding that disappears from the catalog remains removable.

```sh
threadlane agent skills --space work
threadlane agent add Reviewer --role reviewer --skill codex=review --skill claude=lint --skill antigravity=review
threadlane agent edit Reviewer --skill claude=lint
threadlane agent edit Reviewer --clear-skills
```

Repeated `--skill` options replace the whole list. Omitting both edit options preserves it. `threadlane agents` shows saved bindings. Only provider and name travel with the profile. The runner resolves the chosen backend's names on each launch, including after fallback. A name it cannot resolve is skipped: the run continues with the remaining skills, and the task's activity shows a warning naming the skill and why. To restore it, reinstall it on that runner or update the profile. Existing profiles start with an empty list and continue using ordinary provider discovery.

Codex uses the installed app server's `skills/list` and passes explicit `$name` mentions to `codex exec`. The picker offers unique, enabled, non-repository names. Repository skills remain available through Codex's usual discovery. A name that the run directory's repository also defines is ambiguous, so the run skips it with a warning rather than run the repository copy in place of the bound one. [Codex skills](https://developers.openai.com/codex/skills/) · [Codex app server](https://developers.openai.com/codex/app-server/)

For Claude, the picker lists personal directories containing `SKILL.md` under the configured Claude home, except skills whose frontmatter sets `disable-model-invocation: true`: Claude's Skill tool cannot start those, so binding one is rejected, and a bound skill that later gains the flag is skipped with a warning. Threadlane requests each bound skill by name, as `/directory-name`, in a line before the task, and Claude decides whether to invoke its Skill tool. It never starts the prompt with a slash command, which would pass the whole task to one skill as its arguments. Project, managed, and plugin skills remain under Claude's normal discovery and precedence. [Claude Code skills](https://code.claude.com/docs/en/skills)

For Antigravity, install plugins on the hub with `agy plugin install <plugin>`. The picker lists unique skill names from enabled plugins via `agy plugin list --json`. Threadlane asks Antigravity to use the selected skills by name during headless task runs. [Antigravity skills](https://antigravity.google/docs/skills/) · [Antigravity plugins](https://antigravity.google/docs/plugins?tab=cli)

The edit view's **Skill availability** shows, for each worker that can take new tasks in the agent's projects (General when it is bound nowhere), whether it can resolve each picked skill: **Available**, **Missing**, or **Unknown** when the worker is offline, its last report is over 15 minutes old, its provider is not set up there, or it runs an older version that does not report skills. Each runner reports only provider and name for its usable backends' personal skills, at most 256 per provider, refreshed every 5 minutes and on reconnect; no paths or contents leave the machine. It is a preview, read from those reports without a model turn. The runner's check at launch still decides, including skipping a name the run's repository also defines.

#### Import skills from GitHub

In **Team → Skills**, choose **Import from GitHub** and paste a link to the folder of an [Agent Plugins 1.0](https://agent-plugins.org/specification) bundle, the one that holds `plugin.json`. The hub reads it with its `gh` login and shows the source, the full commit, the license, each skill with its files, and what it leaves out: MCP servers, hooks, provider extensions, and skills it cannot import. Nothing is installed until you pick a worker and choose **Install**. The worker then gets exactly the content you reviewed, even if the branch has moved since.

The worker writes the skills to `imported-skills/` in its own data directory, not to the Codex or Claude home, so other spaces and your own sessions on that machine do not see them. Importing runs nothing from the bundle and replaces nothing: a skill whose name is already taken on the worker is left out and reported. A bundle with an unsafe path is refused, and so is one over 256 files or 2 MiB. The source, commit and license text are kept in `imported-skills/bundles/`.

Codex and Claude can use imported skills. Bind one to an agent as above; the run is told where its `SKILL.md` is. Codex must support `skills/extraRoots/set` in its app server. The import result reports the files apart from each provider on that worker: **ready** when its own listing has the skill, **can't use it** with the reason (for example, a Codex that refuses the imported folder, or a provider that does not load imported skills), **couldn't be checked** when its listing failed, and unknown when it gives no reason or the worker is too old to say. Files already in place are not copied again: once the provider is fixed, it picks them up without another import.

The same pane lists, under **Installed by Threadlane**, each bundle imported on each worker of the space, with its source, its commit, the branch an update follows, its skills, and the agents that bind them. Skills from a provider's own folders are not listed and never changed.

- **Update…** reads the bundle's folder again at the latest commit of the branch it was imported from (the default branch if the link named a commit or no branch). It shows the installed commit and the newer one side by side, the full review, the skills the newer revision drops, and the agents bound to them. Choose **Update on** the worker to install exactly that reviewed commit. The worker stages every new file first and puts the installed revision back if any step fails. It refuses the whole update if the newer revision adds a skill whose name something else on the worker already has.
- **Remove…** lists the skills it deletes and the agents bound to them, and deletes them only after you confirm. Only that import's skills on that worker go. Other workers, other spaces, other imports and provider skills stay as they are.

Both need the worker online and on a version that supports them; an offline or older worker shows what it last reported, with the buttons turned off. If the worker's import changed since the review, or the hub restarted and no longer holds the review, the change fails and says so, and nothing is changed. Review again after refreshing the list.

For a shared rollout, preview a bundle and choose **Pin for this space**. The hub retains that exact reviewed revision across restarts, independently of the GitHub branch and other spaces. Under **Space skill rollout**, compare the pinned commit with each worker's last report and click **Sync pin** or **Replace with pin** on the workers you want to change. A worker that already reports all pinned skills also shows any providers that listed them. Offline, out-of-date, conflicting and unknown inventories are shown separately. Preview and pin another revision to change the target, or **Unpin** to stop tracking it without uninstalling anything. Pins do not install automatically, change scheduling, or enable hooks and MCP servers. A sync checks the import shown to you again before writing. Changing the pin does not cancel a sync already sent to a worker; the worker may still finish the earlier revision.

If a worker reports an unavailable inventory after an interrupted skill replacement, check its logs. Threadlane preserves both copies and refuses further skill changes while the live files could disagree with its inventory. Stop that worker before reconciling; preserve its installed inventory and recovery archive, verify the live skills against the recorded revision, and move the archive out of the import directory before restarting.

Explicit bindings require native tools, so lead runs get no skills and run as if the profile had none. Removing a binding affects future requests. Previously loaded instructions may persist in a resumed provider session.

An agent set to `off` never runs in that project, and `send` to a project
whose lead is off is refused. Until milestone 9 every mode above `off` acts as
`on_request`.

Routines wake a project's lead with an instruction on a cadence, as work you
asked for; follow-ups are one-time wakes an agent sets for itself:

```sh
threadlane routines -p web                               # routines and follow-ups not ended
threadlane routine add -p web --every 2h "Check the open pull requests."
threadlane routine add -p web --daily 09:00 "Summarize yesterday."
threadlane routine add -p web --weekdays mon,wed,fri --at 17:30 --zone Europe/Berlin "Plan tomorrow."
threadlane routine pause 3                               # its number, as routines lists it
threadlane routine resume 3                              # at its next occurrence
threadlane routine cancel 3                              # for good
threadlane routine watch-pr 3 acme/web#42                # skip runs while that PR is unchanged
threadlane routine watch-pr 3 --off
threadlane routine triage 3 claude-haiku-5-5              # a cheap model triages its wakes first
threadlane routine triage 3 gpt-5-mini --backend codex    # ...run on a chosen backend
threadlane routine triage 3 --inherit                     # follow the project's triage setting again
```

`watch-pr` is for a routine that only reads one pull request. Before each
occurrence the hub reads that pull request's head, state, checks and reviews
through `gh` (GET requests only). When they match what the last occurrence
saw, and a run handled that occurrence successfully, the occurrence is logged
as "Checked, no change." and no model starts. A first check, any change, a
failed read, or a run that failed or has not finished yet still wakes the
lead.

Lead wake triage is off by default. When it is on, a cheap model sees a
lead wake first, with a short summary of the project's open tasks, and
answers only "stay silent" or "escalate". Staying silent wakes nothing and
records its reason ("Triage model stayed silent: …"): a routine's or
follow-up's in its run history, and every silenced wake, with the reason, in
the project's "Recorded, not acted on" section. Escalating starts the lead as
before. The triage model never acts and never
messages you. Your messages, routines you run from the app, answered
decisions, task results (failed, stopped or finished), stops, follow-ups
that answer a Space lead's ask or continue work you asked for, and on GitHub
reviews, merges, approvals and anything on the branch or pull request of a
running or ended task (not a cancelled one, whose work was given up) always
wake the lead without asking it, and so does any error, timeout or
unclear answer. Set the model per kind of wake (`routine`, `follow_up`,
`github`, `outside_event`) in the project's Setup → Team page, per routine
with `routine triage`, as the space's default on its Team page (Team,
routines, usage), or as the hub's default. A project's own setting wins,
then the space's default, then the hub's; Team says which one applies, and
**Follow space default** (or **Follow hub setting** when the space sets
none) drops a project's own setting.
Each kind also names the backend that runs its model (claude, codex,
antigravity or opencode). Setup offers the backends the hub machine can run
and, once its models are synced, that backend's models. A model listed only
under another backend is refused. With no backend named, the model runs on
the hub machine's first free backend, as settings saved before backends could
be chosen still do. A chosen backend that can't run when a wake comes wakes
the lead.

```toml
# space.toml
[triage]
routine = "claude-haiku-5-5"                          # first free backend
github = { backend = "codex", model = "gpt-5-mini" }
```

`add` takes exactly one cadence: `--every` (minutes, or with a unit, such as
`90m` or `2h`), `--daily HH:MM`, or `--weekdays` with `--at HH:MM`. Times are
local to `--zone`, this computer's time zone by default. `pause` and `cancel`
work on follow-ups too.

In the desktop app, the new routine form shows the next three runs in the
routine's time zone before you create it.
Open a project's **Routines** to run an active or paused
routine once. **Run history** shows when each occurrence started, its outcome,
and any reply or delegated tasks. A manual run keeps the original cadence.
In the space sidebar, **Routines → Agenda** shows recent and upcoming runs,
including tomorrow in your local time zone. **Usage** groups runs by project, agent and
backend. Sort by most tokens, highest reported cost, or project, and expand a row
to open the tasks behind it. For Claude and Codex reports that include cache
usage, **Cached input** shows what share of measured input was read from cache,
alongside the number of runs with a usable measurement. Missing reports are not
treated as zero or used to estimate billing. **By routine** shows, for each
routine, its runs, their median reported tokens and total reported cost, with
how many runs reported each, and links to its run history. A run that took
several routines' events at once counts once, in a shared row that names them.

From a project's **Tasks**, open **Outputs** to search published pull
requests, saved reports and attached images.

Repositories a project's tasks work in:

```sh
threadlane repo add api git@github.com:me/api.git -p web --branch main
threadlane repos -p web
```

A remote can be registered once per space. A task names the repositories it
works in by these names; the hub's runner clones each one under
`<data dir>/workspaces` with your own `git` login and gives the task its own
worktree on the branch `threadlane/<task id>`. What a run leaves uncommitted is
committed there when it ends. Task agents are refused `git push`, `gh pr
create`, `gh pr merge`, `gh release`, and `gh repo delete`: Claude through
`--disallowedTools`, Codex through execution policy rules the runner writes to
`.codex/rules/threadlane-deny.rules` in the worktree for the length of a run.
Antigravity applies the command prefixes as session-scoped deny rules.
OpenCode gets them as `deny` rules on its shell permission for the run.
Tasks that work in repositories run only on a machine where `gh auth status`
succeeds; elsewhere they wait, and say why.

A project can also keep up to 10 named HTTPS reference links, such as a design
spec or a runbook. Add them in the app under **Setup → Repositories, links and
machines**. They show on the project page, and each task session that starts in
the project, delegated tasks included, gets the list as optional references.
Threadlane never opens the links itself and refuses addresses with a user name
or password in them. An edit does not reach a session that is already going.

Publishing goes through you. A task agent asks with `publish_branch` (push its
branch) or `open_pull_request` (push it and open a draft pull request); each
call becomes a decision, shown in the feed as a card, and the task waits on
you:

```sh
threadlane decisions                    # what waits on you, in every space
threadlane answer D-0001 approve        # or: decline --note "add tests first"
```

`-s <space>` picks the space; decision ids are per space. Once approved, the
hub's runner performs exactly the call you approved, once, with your own
`git` and `gh` logins, and the agent carries on with the outcome; the branch
and pull request are recorded in the task's result. A decline reaches the
agent with your note.

If your release tooling reads pull request titles, as Release Please does with
Conventional Commit prefixes, add one line to the project's instructions
(`project/instructions.md`):

```text
PR title prefixes: feat, fix, chore, docs, refactor, perf, test, ci, build
```

Prefixes are lowercase words. The list ends at the first other word, so you
can add a short note after it. If that note contains a comma, the hub can't
tell where the list ends, so it ignores the whole line.

Task runs that work in a repository are then told the form,
`<prefix>[(scope)][!]: <summary>`. A task's `open_pull_request` is refused
until its title has that form. So are `edit_pull_request` with a new title and
`mark_ready` on a pull request from a task branch. The agent gets a message
saying how to fix the title. Pull requests from other branches, such as
Release Please's own, are never blocked. If the hub can't read a pull request
from GitHub, it lets `edit_pull_request` and `mark_ready` through rather than
guessing.

Where the hub's machine has `gh` logged in, the hub reads GitHub through `gh
api`, with GET only: your notifications, and for each active task's branch
and pull request its check runs, reviews, and comments. It never writes and
never marks a notification read. An item about a task's branch or pull
request goes to that task's lane, as work you asked for; anything else about
a registered repository goes to its project's lead, recorded but starting no
run while the lead is `on_request`; items about other repositories are
dropped.

When every model account the space can use has reached its usage limit, tasks
wait as blocked instead of failing, the feed gets one notice saying when work
should resume, and one more when it does. `[timing] usage_limit_fallback_secs`
sets how long an account waits when the backend did not say.

## Add a worker machine

Open **Machines → Add worker** to share a worker across projects. To dedicate it to one project, expand **Limit to one project** in the worker setup. From the command line:

```sh
threadlane worker invite -s work -s personal          # on the primary: one tlw2- code
threadlane worker invite -s work -p web --guest       # someone else's computer: one project only
threadlane worker join tlw2-…                         # on the worker computer
threadlane hub start                                  # the worker's service serves every space it joined
threadlane worker leave <id>                          # stop working for one (ids in `threadlane hub status`)
```

A computer is either the primary (it has spaces) or a worker (it joined
spaces); the commands refuse to mix the two. The worker appears in each space
and uses its own local coding-CLI logins; the code does not grant desktop
access. A guest worker is only ever admitted for one project and is marked
guest. A code lasts ten minutes. A worker set up with an older release (`threadlane-hub
--data-dir DIR worker-join`) moves into the service with `threadlane worker
adopt DIR`. The run slots of every space the worker serves come from one pool.

Both computers need to reach each other on the private network. New tasks in unpinned projects go to the first eligible machine to claim them: the hub or a worker pooled for the space. A pooled worker needs a compatible, logged-in coding CLI, a free run slot, and a GitHub CLI login for repository-backed tasks. It uses its own Git and SSH credentials; repository-specific access is verified by checkout, not by enrollment. Lead conversations stay on the hub. Explicit project pins stay in effect, and previously assigned work and reviews stay on their original hosts. Disconnecting or removing a worker does not move its unshipped worktrees. To remove an app-paired worker, use Machines.

Before rebooting or servicing a worker, choose **Pause new tasks** in Machines, or run `threadlane pause-worker <machine-id>`. The worker shows **Draining** while its current run finishes, then **Paused**. Unpinned tasks go to another eligible machine. Tasks pinned to the worker, or with a worktree on it, stay queued and say they wait for it. The pause applies to that space only and lasts through reconnects and restarts. **Resume**, or `threadlane resume-worker <machine-id>`, undoes it without pairing again.

The hub applies the same claim rules to every run. Lead conversations stay on the
hub. For task runs, worktree ownership wins over a project pin; without either,
the hub or an eligible space worker can claim the task. Existing enrollments and
unexpired invitations carry forward on upgrade. For manually configured installations,
the `worker-key` and explicit-address `worker` commands still work with
`[[remote_workers]]` in the hub config. Those entries are loaded as project pins
each time the hub starts. An existing app pin takes precedence over a legacy pin.

## Desktop app

To open an existing space on another computer, choose **Space settings → App
access → Invite an app** in the connected app. On the other computer, open
**Add space → Join a space** and paste the app join code. This only connects
the desktop app. To run tasks on another computer, use **Machines → Add worker**
and its separate worker code.

The app shows every paired space at once: Home with what needs you, what
runs and what finished; each project's task board, conversation with its
lead, and agents' modes; a task's timeline; and the machines of each space.
macOS shows its notifications only from an app bundle, so build one:

```sh
scripts/bundle-desktop.sh                  # target/Threadlane.app, ad-hoc signed
```

Start a hub and pair the app's client directory with it, as for the
command-line client, then open the app with that directory:

```sh
cargo run -p threadlane-client -- space new work
cargo run -p threadlane-client -- hub run         # leave it running
threadlane hub add work ~/.local/share/threadlane/spaces/<id>   # or: threadlane space join <code>
open --env THREADLANE_CLIENT_DIR="$HOME/.config/threadlane" target/Threadlane.app
```

A space the app makes is registered with the service and started by it; the
app restarts the service when it is on an older build.

Without `--env`, the app uses the same default client directory as
`threadlane`. `THREADLANE_DESKTOP_OPEN` opens a screen at start: `home`,
`agents`, `machines`, `<space>/<project>[/chat|/tasks|/memory|/setup]`, or
`<space>/T-0001`.

## Long and live tests

The database gate of `Plan.md` §18.1 runs briefly in `forge test`. The full
gate kills a writer thousands of times:

```sh
THREADLANE_CRASH_GATE_ITERATIONS=3000 forge test --release -p threadlane-store \
    --test crash_gate -- --nocapture
```

The live tests run the real `claude` and `codex` on your logged-in accounts
and are ignored by default:

```sh
forge test -p threadlane-backend-claude -- --ignored   # the driver against claude
forge test -p threadlane-backend-codex -- --ignored    # the driver against codex
forge test -p threadlane-hub -- --ignored              # the hub binary end to end
```

The backend conformance suite (`Plan.md` §16, in
`threadlane_testkit::conformance`) checks what the system relies on from each
backend: an unattended run with full access, the event stream, the system's
tools, resume by id, each deny rule refusing its command, and the usage limit.
`forge test` runs it against fake `claude` and `codex` scripts (they need
`curl`). Run it against the real tools whenever one of them is updated:

```sh
forge test -p threadlane-backend-claude --test live -- --ignored real_claude_passes_the_conformance_suite
forge test -p threadlane-backend-antigravity --test live -- --ignored
THREADLANE_OPENCODE_MODEL=<provider/model> forge test -p threadlane-backend-opencode --test live -- --ignored
THREADLANE_CODEX_MODEL=<model> forge test -p threadlane-backend-codex --test live -- --ignored real_codex_conforms
forge test -p threadlane-backend-codex --test live -- --ignored the_deny_rules   # codex execpolicy check only; no model
```

A real usage limit cannot be provoked, so that row is checked only against
the fakes. `THREADLANE_CODEX_MODEL` is optional; unset uses Codex's default.
