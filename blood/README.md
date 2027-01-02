# Threadlane in Blood

Install [Blood](https://github.com/anomalyco/blood) 0.0.28, as pinned in the root `workspace.blood`. From the repository root on Apple Silicon with Xcode Command Line Tools installed, run

```sh
export PATH="$HOME/.blood/bin:$PATH"
export BLOOD_CC=/usr/bin/clang
make run
```

On Linux, `make build` needs clang 19 or later and the development packages for
Wayland, xkbcommon, xcb, HarfBuzz, FontConfig and FreeType. On Ubuntu 24.04:
`clang-19 pkg-config libwayland-dev libxkbcommon-dev libxcb1-dev libxcb-randr0-dev
libharfbuzz-dev libfontconfig-dev libfreetype-dev`. Set `BLOOD_CC=/usr/bin/clang-19`.
The window's renderer there is [wgpu-native](https://github.com/gfx-rs/wgpu-native/releases/tag/v29.0.1.1)
29.0.1.1. Copy `include/webgpu` from its release to `/usr/local/include` and
`lib/libwgpu_native.a` to `/usr/local/lib`. Leave out the `.so`, so that the renderer
ends up inside the program. Without it you get the worker, the hub and the terminal
commands, and no window.

## Run and resume a task

Sign in to the agent CLI on each machine where it will run. The Blood app
uses the CLI's PATH and credentials on that machine. From the repository
root, `make run` targets the checkout. Override it with
`THREADLANE_WORKSPACE=/absolute/path/to/repo make run`. Launching the binary
directly uses its working directory by default. This setting applies to Local. Each SSH worker has its own workspace.

A project opens on **Chat**, with its tasks on the next tab. The **Tasks** board starts with your own saved cards or an empty checkout.
The **+** beside **Projects** adds an existing local directory by absolute path. Switching
folders changes the local working directory and isolates tasks, drafts and
history. On startup, the launch directory selects the active project. Existing
boards from the three-slot preview retain their saved content.

**Chat** is a conversation with a project's lead, who answers your questions and
proposes tasks for the rest of the team. Your team gets a member called **Lead** by
itself, on an agent CLI that is installed, with a second one as its backup if there is one. Change it in **Team**, or choose
another member or nobody under **Project settings → Project lead**, or with
`threadlane project lead NAME`. You can also pick another member in the message box.
Everyone answers with the model and effort set in **Team**. Without a team, pick a CLI, which uses its default model. A message is not a task
and stays off the board. When there is work to do, the agent proposes tasks. Once
you approve them, they show up below its answer with their state, and open from there.
Each project keeps one persistent conversation. Its runtime session is internal: it continues while the selected role, provider, model and machine stay compatible; when they differ, the agent fails or is unavailable, or the conversation grows long, it starts a fresh internal session with the latest messages and project context. The timeline and the chat you see stay the same.
The page follows new messages until you scroll up. Older local
messages stay visible and are never sent automatically.
You can send more while an answer is being written. Those messages wait, go in
together after it, and can be taken back until then.

1. Choose **New task**, enter a prompt, select **Create task** and open the card.
2. Select Codex, Claude, OpenCode or Antigravity and a machine. Choose **Run task**.
3. If approval is required, open **Inbox**. Check the machine, workspace and
   prompt, then approve once or decline. A run waits up to 24 hours for its first answer, and Claude's tool
   calls wait up to one hour. A missing answer expires closed.
4. Reopen the task for the result. Enter a follow-up and choose **Resume**
   on a specific run. Starting a new task run creates a fresh session.

While a task is running or waiting for capacity, choose **Queue follow-up** or use
`threadlane queue T-1 "Also test CSV export"`. One text message can wait per task.
Check it with `threadlane show T-1`. Choose **Withdraw** or use
`threadlane withdraw T-1 ID` with the number shown. Withdrawal restores the
text to the desktop editor. Once it becomes a run, the usual **Take back**
and **Stop** controls apply.

The message goes to the same session in a separate turn after a successful run.
It never answers a question or approves an action. The usual launch rules apply.
A stopped, failed, superseded or sessionless run leaves the message held for
withdrawal. Scheduled waits still use the usual reply and Inbox controls.

Threadlane saves the provider's native session ID and routes follow-ups to
the original CLI and machine. Keep the same login, checkout and worker name.
The CLI must still retain that session. The worker flags a changed session ID
in history. Older runs without a session ID can only start fresh.

New projects use Auto. To require launch approval, choose **Ask before every
start** in **Approvals**. Tasks of a plan you approved and routines you added
start without asking again. A CLI
requiring a terminal can fail in this noninteractive worker. OpenCode needs
version 2, installed as `opencode2`.

While an agent works, its task shows its latest messages and steps. The final
answer replaces them. `threadlane show T-1` prints the same.

**Attach** adds images to a message, a reply or a task's first run, and Command-V in the box
pastes one. PNG, JPEG, GIF and WebP work, up to 8 images and 2 MB in one message. A Mac makes
larger ones smaller first. The agent gets them as files it can read, on any machine. In the
terminal, add `--image FILE` to `threadlane chat`, `reply` or `run`, once for each image.

**Take back** puts a message back in its box, as long as no agent has read it. A message
that starts without a question waits three seconds for that. In the terminal:
`threadlane unsend T-1`.

## Find your way around the app

**Home** lists what needs you, what is running and what finished, in every
project. **⌘K** or **⌘P** opens the quick switcher to search tasks, results,
projects and commands. **Settings** (⌘,) holds the light and dark theme, starting
at login, updates and all shortcuts.

- Press **G** while reading older Chat messages to jump to the latest message.
- Press **/** to focus the visible Chat or task follow-up composer. On an active
  project's Tasks list, it opens Chat and focuses its message box. These plain
  keys do not intercept typing in text fields or send messages.
- In Inbox, one question is open at a time. ⌘↩ approves it, ⌘⌫ declines it, the
  number keys pick an answer, and ↑ and ↓ move to another question.
- **Review** on a run shows every changed file. Click a line to quote it in your
  reply, shift-click to quote up to another line, or click a `@@` line to quote
  that whole part.
- The Tasks page has a board, a list and a graph of which task waits for which.
- Type `@` in a chat, a new task or a reply to name another task. In a chat or a
  new task it can also pick the agent.

## Install, update and notifications

`scripts/bundle-blood.sh` builds `blood/Threadlane.app` for macOS 15 or later.
`blood/install.sh` installs the latest release in `~/Applications` and links the
terminal command as `threadlane` in `~/.local/bin`. The Rust app uses the same names, so
the script stops and says what to remove if it identifies that one. If an existing command cannot be probed or identified, it stops, leaves it unchanged and says how to inspect it. **Settings** in the app, or `threadlane update`, looks for a new
version and installs it. Both check the project's detached manifest signature
and the archive checksum before installing. The standalone `install.sh`
requires the `minisign` CLI (`brew install minisign` on macOS or install the
`minisign` package on Linux); it refuses missing or invalid release signatures.
The in-app updater verifies the pinned key itself and needs no extra tool. The hub
restarts with it, and running agents continue.

### macOS signing and permissions across updates

The bundle identifier stays `dev.threadlane.blood`. The current public macOS
release channel uses ad-hoc signing: its designated requirement is bound to
that executable's hash, so macOS can ask again for privacy or notification
permissions after an update. The project's signed release manifest protects
archive integrity, but does not provide an Apple signing identity. See Apple's
[TN3127: Inside Code Signing: Requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements/).

The installer and app updater verify the old and incoming app signatures and
bundle identifiers before replacing anything. For a certificate-signed app,
both versions must satisfy each other's designated requirements and use the
same signing team; a release with an ad-hoc or different identity is refused.
Existing ad-hoc installations can still update, with a warning that macOS may
ask again. Switching signing channels can require a new, ordinary OS approval.

For a personal Mac with an existing Apple Development or Developer ID
Application identity, there are two explicit local options:

- Build a reviewed release checkout with `SIGN="<your existing identity>" scripts/bundle-blood.sh`.
- Stage an official release archive after verifying its detached manifest
  signature and checksum (requires `minisign` and Python 3):
  `CURRENT=/Applications/Threadlane.app SIGN="<your existing identity>" scripts/sign-local-macos-release.sh 0.3.2 "$HOME/Threadlane-personal.app"`.

The second command signs only the verified staged archive using your existing
keychain identity, signs the nested helper first, checks the result, and never
installs it. Choose an unused output path in a folder you own that is not writable
by other users. The verified private staging bundle is published by an atomic
exclusive rename; an existing output is never replaced. `CURRENT` is optional; when provided, an existing signed app and
the staged build must satisfy each other's designated requirements before the
staged output is made available. Review the old and staged designated requirements using
`codesign --display -r- /path/to/Threadlane.app`. Quit Threadlane and use the
normal macOS installation procedure to explicitly choose the signed app. Use
that same signing identity/team on every later release. For certificate-signed
local installations, the in-app updater refuses today's ad-hoc public release;
stage each later release with your identity rather than silently changing it.
Neither command imports certificates, modifies the keychain's trust settings,
removes quarantine, resets permissions or bypasses macOS approval.

For public distribution, configure a dedicated **Developer ID Application**
identity belonging to the release team's stable Apple team. Use an ephemeral
CI keychain and secured certificate credentials, sign the nested executable
and app with hardened runtime (`--options runtime`) and secure timestamp
(`--timestamp`), submit the signed archive to Apple's notary service, staple
and assess the app, then pack the final signed/stapled app and sign its release
manifest. Do not use an Apple Development identity for public notarization.
Apple's [notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
explains these requirements. Current release CI has no Developer ID/notary
credential configuration; enabling that distribution channel requires the
release owner to provide valid credentials. Keep credentials outside the
source and artifacts; never fall back silently to ad hoc once a signed public
channel is configured.

On Linux with glibc 2.38 or later, such as Ubuntu 24.04, on x86_64 or arm64, the same
`install.sh` puts one program in `~/.local/bin`, with the command `threadlane`: the window, the worker,
the hub and the terminal commands. It also adds **Threadlane** to the application
menu. The window needs a Vulkan driver, such as Ubuntu's `mesa-vulkan-drivers`. Choosing
folders in a dialog needs `zenity`; you can also type their paths. GNOME on Wayland draws no title bar for it, so move the window with
Super and drag, or start it with `env -u WAYLAND_DISPLAY threadlane`.

Up to version 0.2.0 the app was called Threadlane Blood and its command `threadlane-blood`.
An update from inside such a version keeps those two names. Run `install.sh` once to change them.
Your board stays in `~/.threadlane-blood`, and `threadlane-blood` still works.

To publish one, raise the version in `package.blood` and `updates.blood`, merge
it, and run the **Blood** workflow on `main`.

Opened from the Finder, it starts on the project you added last, or asks for a
folder, and takes the PATH of your login shell so that it finds your agents.

The app shows a notification when an agent has a question, when GitHub has news
about a pull request and when a run fails. A question gets one reminder after 10
minutes, and its notification goes away once you answer it anywhere. Click a
notification to open the Inbox or the failed task. The Dock icon counts what
waits for you.

You can answer in the notification: **Approve once** and **Decline**, the choices an
agent offers, or your own words. These buttons appear only when the whole question fits in the
notification. Otherwise its button opens the question in the app. An answer counts only for the
question that was shown, and a locked Mac asks you to unlock it first.

On Linux this depends on the desktop. GNOME and KDE show the buttons, and KDE also lets you
write an answer there. COSMIC shows none, so pressing a notification opens the question. If a window
is already open, Linux does not bring it to the front. Notifications there need systemd or elogind.

While the window is closed, the hub shows the notifications of each space on this computer,
and pressing one opens the app. A board linked from another computer shows none then. macOS asks
for permission the first time the window has something to show, and the hub never asks.

In **Settings** you can set quiet hours, during which notifications wait,
and have finished work and GitHub news shown together every 30 minutes or every hour. More
than three at once become one. macOS shows none of these while Threadlane is in front. It also refuses them for an app in a temporary
folder or started with `make run`; the Dock count still works there.

## Choose a model

Runs use the default model of the agent's CLI. To pick another, open **Default
model** on the task page or in Team. Chat and routines use the model of the team member you pick. Type to search, move with
the arrow keys and press Enter. A model with effort levels has a second list for them.
In the terminal, add `--model` and put the effort after `#`. `#high` alone keeps the
default model:

```sh
./blood/threadlane models codex
./blood/threadlane run T-1 codex --model gpt-6-luna#low
```

Follow-ups, a lead's report and a routine's runs keep their model. Tasks from a
lead's plan use the lead's model when they use the same agent. The list comes from
the CLIs on this computer. For another machine you can type any name. The window
forgets your pick when it closes.

## Tidy up projects and tasks

The **+** beside **Projects**, or ⌘O, makes a project: give it a name and add one or more
repositories. Without a name it goes by the folder of its main repository. The gear beside
**New task** changes the name and the other repositories, or archives the project. An archived project
leaves the sidebar, its routines pause, and nothing runs there until you restore it from
**Archived** or make a project with the same main repository. Only an archived project can be deleted.
Deleting removes its tasks, results, notes and rules from Threadlane. Your folder and
its branches stay.

**Archive finished tasks** in Settings takes tasks off the board 1, 7 or 30 days after
they are done. A task with an open pull request, or one that other open work needs, stays.

⌘K also searches what you asked and what agents answered, in every project.

```sh
threadlane search "csv export"
threadlane project name "Web shop"
threadlane project archive
threadlane tidy 7
```

## Several repositories in one task

Add every repository that a project's work touches when you make it. Later, use the project's
settings, **Add repository** under the new task on the **Tasks** tab, or the terminal. The main
one is where Chat runs. You choose it when you make the project, and it stays the same after that:

```sh
threadlane project with ../api
threadlane project without api
```

Each task then gets a copy and a branch in every linked repository, made when it runs.
Review shows all changes together, with `api/` in front of the files from there. A request
for a pull request opens one draft for each repository that changed, and news from any of
them goes back to the agent. A linked folder that is a project itself starts from that
project's branch. Chats and leads can read the linked folders. For remote work, add each linked repository as its own project and attach its matching Git checkout to the same worker in Machines. Cloud relay mappings use the same explicit project enrollment on both ends. A remote task requires fresh verified revisions for all repositories and runs in their original isolated worktrees; missing or changed mappings block the whole task. New work can instead choose Local. Remote linked publications keep the ordinary owner review for every changed repository, and do not use a single-repository standing approval. Do not move the original session to another machine to recover it. Automatic remote cleanup retains these linked copies together rather than reclaiming one repository on its own.

## Keep work apart with spaces

A space is a board of its own, for a client or for private work: its own projects, tasks,
notes, team, machines, rules and CLI sign-in folders. Make one in **Settings → Spaces**, and switch
in the sidebar, which also shows how many things wait in each. A notification tells you
when another space needs you. All spaces share this computer's run slots, and an agent in
one cannot read the board of another.

```sh
threadlane space new work
threadlane -s work add "Draft the proposal"   # in a folder that work should have
threadlane space export work work.tlspace
threadlane space import work.tlspace          # on the other computer
```

**Settings → Spaces** has the same: **Export** and **Delete** beside each space, and **Import from
file** under **Add a space**. Deleting first shows what will be lost.

Without `-s`, a command works in the space that has this folder, or else in the one you
looked at last. An export holds your prompts, results and rules, so keep it private, and
import only a file that you exported yourself. Routines in it start paused, machines are
linked anew, and each project's folder has to be at the same place as before.

### Local recovery snapshots

While a local space's hub is running, Threadlane attempts a consistent SQLite recovery
snapshot daily and keeps the seven newest completed copies, in that space's private
`recovery/` folder. It retries failures hourly without discarding the previous copies.
The host `/usr/bin/sqlite3` CLI performs a read-only `VACUUM INTO` (including committed
WAL state); Linux users need their distribution's `sqlite3` package. Missing SQLite,
low disk space or verification failure leaves the earlier snapshots in place.
`threadlane check` shows the latest completed backup and any failed attempt.

```sh
threadlane space backup Main                # make one now
threadlane space snapshots Main             # choose a completed snapshot ID
threadlane space recover Main SNAPSHOT-ID Recovered
# Review the displayed counts, then run the printed --confirm CHECKSUM command.
```

Recovery always creates a new space, never replaces the source board or deletes the
snapshot. It verifies the stored SHA-256, schema and database integrity before
publishing the isolated copy. Only the matching current database schema is accepted;
older backups remain available for recovery with the matching app build. Restored
projects and routines are paused, in-flight runs stopped, previously approved
questions retained as history only, and automatic approvals/worker mappings reset.
Queued and waiting merges need fresh approval. If a merge was being sent when the
snapshot was taken, check GitHub for its outcome. Recovery never retries it.
Old agent sessions and worktree references are cleared from the recovered board to
prevent replay or accidentally operating on the original checkout. Re-enroll workers
and review the recovered board before explicitly resuming projects and routines.

Snapshots contain the database (which may include sensitive prompts, notes, results
and diffs), not agent sign-ins, relay pairing keys, working directories, Git branches
or external files. They stay on this computer; keep the folder private and make a
separate backup if you need protection from loss of the computer.

## Open the board of another computer

If you can sign in to your other computer with SSH, its board can show up here as a space:

```sh
threadlane space link desk my-mac         # my-mac is a host in ~/.ssh/config
threadlane -s desk tasks                  # runs over there
threadlane space delete desk              # removes only the link
```

In the window, type the host under **Settings → Spaces** and press **Link its board**.
**Unlink** removes only the link. The sidebar names the computer beside the space and warns
when it cannot be reached. If a click takes longer there, the window says that it waits.

Nothing has to be paired, and nothing new listens on the network. Tasks, agents and your
answers stay on the other computer: a click here is done there. It needs the same version
of Threadlane, installed with `install.sh`, and SSH has to know its host key and work
without asking for a password. Without a connection you can still read the last copy, which
is kept on this computer. Folders and files that you name are those of the other computer.
With several projects there, say which one: `threadlane -s desk -C /home/me/app tasks`.
To give a project a repository of that computer, type its path in the project's dialog.
Signing in to a CLI opens a browser, so do that over there.

## Use Threadlane on an iPhone

A first version runs in the iOS Simulator on the Mac that has the board. With Xcode installed, on Apple Silicon,
run this in the folder above this one. Go on after the first line once an iPhone has started:

```sh
open -a Simulator
scripts/build-ios.sh
xcrun simctl install booted blood/Threadlane-iOS.app
xcrun simctl launch booted dev.threadlane.phone
```

Turn on **Settings → General → Let a phone connect to this space** in the window on the Mac, and
type the code shown there into the phone, or scan a code as below. The phone then has Home, Inbox, Chat and Tasks of that
space. What you press is done on the Mac, which has to have its window open and the same version
of Threadlane. Without a connection you can still read the last copy.

The Mac listens only on its own address, 127.0.0.1, so nothing else on the network can connect.
Whoever has the code can start agents, so keep it private. Turning the switch off and on again
makes a new one. One phone connects at a time.

A real iPhone connects through [your own relay](../relay-client/README.md#pair-an-iphone), which passes on
encrypted data that it cannot read. Sign in to it in the same place, press **Connect an iPhone** and scan the code
with the iPhone. To build the app for an iPhone, give the script your team and a
provisioning profile that lists the phone: `TEAM=… PROFILE=… scripts/build-ios.sh`. The connection
closes when the app goes to the background and comes back when you open it.

## Set up the agent CLIs

**Settings → Agent CLIs** lists the agent CLIs on this computer with their version, whether you are
signed in, and a newer version if npm's registry has one. **Update** runs the CLI's own
update command, and waits until no run here uses it. **Sign in** starts the CLI's own
sign-in in your browser. Threadlane never sees your password.

For each CLI you can also choose:

- a default model for new runs that name none,
- the folder its program is in, if Threadlane finds the wrong one or none,
- for Codex and Claude, a folder of its own for settings and sign-in. Use this to run
  agents with another account than your terminal. A follow-up needs the folder that its
  session began in.

In the terminal:

```sh
threadlane clis
threadlane clis update codex
threadlane clis model claude opus#high
threadlane clis folder codex ~/.codex-work
```

### Named account profiles (Codex and Claude)

On a machine where agents run, use a separate authorized local profile for each account:
```sh
threadlane clis accounts codex add work 100
threadlane clis accounts codex add personal 50
threadlane clis accounts codex check work
threadlane clis accounts codex
threadlane clis accounts codex disable personal
```
The add command prints the CLI's own sign-in command for its private directory. Sign in separately and run check before it is eligible. Named Codex profiles require a file-backed ChatGPT sign-in exposing a stable account and user IDs (or a per-login owner ID); Claude profiles require a CLI status exposing account identity. The app hashes that identifier locally, checks it before each launch, and rejects a resume if the account has been replaced. The account pool is configured locally in each space (on an SSH / relay worker, configure it on that worker). Use only independently authorized accounts and respect provider plan limits. Higher priority is preferred; quota cooldowns are local and persistent. A named pool replaces implicit default selection for new sessions of that CLI. A native session remains tied to its original profile; disabling or changing eligibility does not switch that session to another account. Legacy sessions with no binding are not resumed through a named pool. If all eligible accounts are cooling down, an unstarted run waits without holding a worker slot. Profiles with missing sign-in require owner action. No account credentials or bindings are copied to the hub, a space export or the relay. Settings shows local profile summaries. Hub and workers must use matching builds: older hubs cannot interpret the new account-wait result safely.

### Claude subscription access

When Claude Code refuses subscription access, Threadlane keeps the failed turn and its worktree for review. The message does not establish a billing cause. There is no timed retry or automatic handoff. A native session still requires the original machine and account.

Workers compare an opaque identifier derived from the verified login, so different profile names for that login share the hold. Unmanaged defaults have unknown identity and share one separate hold. A fresh task can still use another enabled, verified profile. The worker checks again after waiting for capacity. Already running turns are left alone.

Use `threadlane clis access Claude` on the hub to list holds without contacting Claude. Match the hold ID in the failed turn. Verify access independently with the account owner before using `threadlane clis access Claude restored HOLD` with that ID. This clears only the matching hold. It does not restart failed work. Inspect partial edits before resuming or explicitly assigning a new task. Never paste credentials or payment details into a task.

## When an agent hits a limit or an outage

A run that reaches a usage limit keeps its place and continues when the limit
resets. The task shows the time. If the CLI does not say when that is, Threadlane
tries every half hour for a day. After an overload or a lost connection it tries
again after 30 seconds, 2 minutes and 8 minutes. You approved the run already, so
it does not ask again. Stop withdraws a waiting run, for example to give the task to
another agent. Any other failure, such as an expired login, ends the run and shows
the CLI's own message.

## See what agents used

**Usage** in the sidebar shows tokens and cost for the last 7 days, 30 days or all
time, by agent, by project and for the ten tasks that used the most. Run history and
`threadlane show T-1` give it for each run. A follow-up counts only its own share.

- Claude and OpenCode report a price. It is what the API would charge, also when you
  have a plan. Codex and Antigravity report only tokens.
- Plan limits show how much of Codex's and Claude's limits is used. Threadlane asks
  Codex when you open the page. Claude tells it with every run on this computer, so its
  numbers are as old as the last run.
- Runs from before this existed are not counted.

**How runs went** counts the runs that ended in that time, and shows how long agents
worked, how long runs waited to start and how long your answers took. Each is the middle
value, with the longest beside it. Times are kept from this version on.

In the terminal: `threadlane usage`, `threadlane usage 30` or `threadlane usage all`.
`threadlane feed` follows everything as it happens, in every project of the space.
`threadlane history T-1` lists when each run of one task waited, asked, worked and ended.

**Approvals → Past decisions** and `threadlane decisions` show the latest 40 answers in
a project. Use the run number to match an answer to **Run history** or
`threadlane history T-1`. The source identifies the channel or automatic rule,
never a person. Scope describes the request or project rule at the time. Later
settings changes leave that record intact. Older entries show unknown source
and scope when the board did not record them. Update linked clients and the
hub together for board schema 39 and linked protocol 41.

## Give agents a role

**Team** holds agents with a role: a name, instructions, a CLI, a model and an effort.
**Add agent** and **Edit** open the same dialog, which says what each choice means. Pick an agent
wherever you pick a CLI: for a task, a goal, Chat or a routine. Threadlane puts the
instructions before the first message of each session. A lead sees your team and
can give each task to the member that fits. The plan you approve names them.
It also sees each member's CLI, the machine its work runs on and whether that machine is
busy, paused or offline, and why a member cannot take work. A plan for a member with another
machine than the lead's always waits for your approval.

A member can have a backup CLI. A new, unstarted Chat message may select an
explicitly configured backup when the primary is cooling down. A started
session never switches CLI, model, machine, account or checkout automatically.
A fresh message is not a replay of a previously launched task. Antigravity
still asks before it starts a chat when its access cannot be limited.

When a worker reports that account selection is cooling down **before launch**,
the run parks with a persisted next eligible time and bounded retry count. It
holds no compute slot. A started ordinary Codex or Claude session can retry
only with its explicit original model, authenticated account alias, unchanged
sandbox policy and native session, and its exact clean single-repository Git
worktree checkpoint and station identity. The worker verifies those again
before starting. Older workers reject the retry marker. Glitches back off at
30, 120 and 480 seconds (at most three retries); account/quota waits respect
the provider's stated wait and stop after at most 48 retries. A default model,
OpenCode or another unverifiable CLI login, missing/replaced/dirty checkout,
changed policy, a separate report-format launch receipt or exhausted retry budget leaves the work retained for explicit
review. No automatic backup resumes it. The Lead also cannot replay a held
retry or uncertain stopped/disconnected claim. Start it directly from its task
after reviewing prior effects. These checks grant no permission to push, merge,
or perform a tool action.

A member can have a limit on how many runs it has at once. The next ones wait.

The team is the same for every project. In the terminal:

```sh
threadlane team add Reviewer claude "Look for bugs. Change nothing." --model opus#high --backup codex
threadlane run T-1 reviewer
```

## Decide what needs your approval

New projects start in **Auto**. Open **Settings → Agents** to choose
the default for future projects and a maximum for the entire space. Existing
projects and team members keep their saved limits. To start new projects in
Ask mode, run `threadlane approvals default ask`. To restrict every project,
run `threadlane approvals ceiling ask`. Lowering a limit leaves active runs
alone and blocks new delegation beyond that limit.

Each project's **Approvals** tab offers four modes, **Ask**, **Start**, **Trust** and **Auto**, and
shows what agents then do without asking. If the space's maximum is lower, it says so.

- **Ask before every start**. Tasks and follow-ups wait in Inbox. A
  message you send in Chat starts at once, because the agent only reads there.
  Antigravity still asks, because it has no read-only switch, and so does
  `threadlane chat` in the terminal.
- **Start what I ask for** starts your tasks, follow-ups and messages at once. Claude
  still asks before it uses a tool.
- **Also let Claude use its tools** stops those questions too. Claude
  still asks before it connects to a new site. Use it only for projects you trust.

- **Delegate work automatically** (Auto) includes Trust. In a trusted project,
  `threadlane approvals auto` lets a new goal start its first plan of up to
  12 tasks. The plan must stay on the same worker and in this project.
  In Chat, the project's lead likewise starts up to 12 tasks when it answers
  a message you wrote, and reports once when they have ended. **Stop all** below its
  answer stops them and their reviews without a report. Mixed plans and later
  proposals still go to Inbox.
  The lead also hears when one of these tasks fails, asks something or gets review
  findings. It can answer an agent from your message, the notes or the code, and
  send work back up to two times for each message of yours. What it says to them is in Chat.
  It also hears once when a task has waited 45 minutes without being able to start, or its
  agent has shown nothing new for that long. No model runs to find that out.
  A question that it leaves alone waits in Inbox. Tasks you start yourself do not
  wake it. Eligible tasks that
  finish with changes get a separate read-only review. For goals and tasks of
  your own, sending findings back is manual. Delegated runs use quota and have no automatic retry
  or backup CLI.

In **Approvals → Automatic work**, each feature can be
turned off independently. New projects start with all five enabled. These
choices apply only in Auto. Existing projects keep their worker and news
preferences. New team members follow the project's mode unless you choose
a stricter limit. A configured Reviewer must allow Auto and support read-only
runs.

Run `threadlane approvals` to see the current settings. Use `on` or `off`
to change one of them.

- `threadlane approvals lead off` makes tasks from Chat wait for your approval.
  They also wait when you talk to a member who is not the project's lead, or when
  an agent the lead chose may not work alone here. Chat then says why.
- `threadlane approvals plans off` sends goal plans to Inbox for approval.
- `threadlane approvals reviews off` stops automatic change reviews.
- `threadlane approvals workers on` allows Claude, OpenCode, Antigravity and
  an SSH worker pinned to this project or one of its roles in Machines. Turning
  this off limits delegation to local Codex. Guest machines and
  shared-folder workers are excluded. Codex needs `--ignore-user-config` and
  `--ignore-rules`. Delegated Claude and OpenCode use the OS guard and a
  proxy limited to listed model endpoints over HTTPS. This can block package
  downloads and custom providers. Codex and Antigravity rely on their own
  sandboxes. Antigravity can do work but cannot act as the read-only reviewer.
  Use trusted checkouts and accounts only. A provider can receive project
  data, and these settings do not guarantee isolation from all private files.
- `threadlane approvals news on` sends each batch of GitHub news to a new
  read-only task for the original agent. An unassigned follow or an agent
  without a read-only mode uses the project's lead or Codex. The update is
  marked seen when queued. The reply cannot trigger actions.

**Run with whole team** or `threadlane run T-1 --team [--on MACHINE]` gives
the original task to the first enabled member and an independent copy to
each other enabled member, except the lead. Copies keep the starting branch, dependencies
and goal. Each member keeps its own model and approval limit. This explicit
assignment works in all modes. The results are separate branches.

An agent with a role can be stricter than the project, never looser. In **Team**, choose
its **Approval**, or add `--mode ask` or `--mode start` to `threadlane team add`.
Commands you always allow in a project stay allowed.

To keep an agent out of one project, switch it off under **Approvals**, or with
`threadlane project off codex`. It gets no new work there, a lead does not plan with it,
and it does not step in for another agent. What it is doing goes on.

GitHub changes ask by default. In Approvals → GitHub, the owner can explicitly allow
each supported action per attached repository: `comment`, `title`, `labels`, `issue`,
`open` (draft pull request), `update` (push to an existing agent-owned branch), `ready`
(mark ready and request reviewers), `resolve` (reply to and resolve exact review threads
on the current agent-owned PR at its exact head and base), `merge`, and `release`
(semantic version tag at a checked commit). The opt-in **Routine PR actions** preset
enables only `comment`, `title`, `open`, `update` and `resolve` for one repository; it
never enables merge, release, labels, issues, ready, deletes, security or force-push.
The separate **Allow all supported repo actions** preset explicitly turns on all ten for
one repository. Nothing is granted by default and revoking one scope or a preset takes
effect before the next external effect. Run `threadlane approvals github` to list
settings, or `threadlane approvals github owner/repo merge allow`. Use `routine` for the
ordinary PR preset, `all` for the full preset, and `ask` to revoke. Every grant is scoped to that repository and project only: it
is not unrestricted shell or network access and does not allow raw `gh`, deletes,
credential or security changes, force-push, or edits outside the listed action shapes.
Only Local or remote runs above Ask with fresh policy and worker evidence can use a grant;
a scoped expiring receipt is rechecked against current policy, worker, branch and head
before each external effect, and revocation stops subsequent automatic writes. Merge also
requires current exact-head CI, an independent exact-head approval and protected branch
rules. Release tags require a semantic version and checked commit and never auto-run raw
`gh release` commands. Existing manual requests keep their original approval path. Agent
questions also wait, except those the lead can answer in Auto. The automatic review on
GitHub requests is a rules-based warning about the proposed actions. It cannot approve them.

### Permission reviewer

On the hub desktop, open Settings → Agents or the current project’s Approvals
tab. Select one verified named Local account and a model from its CLI catalog.
The reviewer must use a different provider from the requester. Advisory leaves
the decision on the original Inbox card. Allow once can answer one exact worker
request. Both selections expire after an hour. Pause keeps the selection and
revoke removes it. A fresh selection starts paused. Each review uses the
selected account’s capacity and may incur provider charges.

- Local checks cover only Claude requests for `/bin/pwd`, `/usr/bin/uname -s`
  or `/usr/bin/uname -m`. Existing tool rules still run first.
- Fresh standalone worktree launches must match one of the four task names
  shown in the selector. Follow-ups, plans and delegated work stay on their
  existing paths.
- A single title or label change needs the existing grant for the main
  repository. Selecting that scope adds review to the grant. Pausing or expiry
  leaves it waiting for you. Revoking the reviewer restores the independent
  GitHub grant. Remove the grant in GitHub settings to stop automatic writes.
- In Auto, you can opt into a fast-forward update of an existing draft from
  the same task and checkout. This also requires the repository’s branch update
  grant. New drafts, replacements, releases, merges and
  changes to access always stay outside this reviewer.

The reviewer receives the worker question as untrusted data in a fresh,
time-limited session. There is no substitute provider or account. The board
records the reviewer, reason, action, evidence fingerprint and commit. A
verdict expires after two minutes. Policy or evidence changes invalidate it.
See recent reviews in Approvals and delivered answers under Past decisions.
The practice judge, Lead answers and code review remain separate.

Agents cannot approve or start work in your name. The system lets Claude and
OpenCode, and everything they start, write only to their copy of the project, temporary
files and their own session store. Your settings, login items, Git hooks and Threadlane's
board stay closed, whatever command they use. Codex and Antigravity use their own
sandbox.

Claude and OpenCode are limited in two more ways:

- **Reading.** Your home folder is closed, except for the project, your Git settings, the
  agent's own files and the folders of tools such as Node, Rust or Python. SSH keys, shell
  settings, documents and what you did in other Claude sessions stay closed. So do
  the clipboard, Spotlight, the iOS Simulator and the Keychain, except for Claude's own
  sign-in. Files outside your home folder can still be read. Variables that look like secrets
  are left out, except those ending in `_API_KEY` for OpenCode, because it signs in with them.
  macOS lets programs see each other's variables, so a key in another program's can be found.
  Linux keeps other programs out of sight.
- **The internet.** They reach their AI services, and in tasks also GitHub and the usual package
  registries. For any other site, Inbox asks **Let agents connect to example.com?** Your
  answer counts for that run, and **Always allow** for the project. If a site's name leads to
  your own network, such as a router or a company server, it asks again with the address. Threadlane checks
  that a connection names the site you allowed, but does not see what is sent there. A tool
  that ignores the usual proxy settings has no connection.
  - On a Mac, programs on this computer stay reachable, and others on your network can reach a
    server that an agent starts. Before macOS 27, Go and newer versions of pip cannot check
    certificates here, so they cannot download.
  - On Linux, a run has a network of its own. A test that needs a database or another server
    has to start it in the same run, and you cannot open a server that an agent starts.

npm, Cargo, pip and similar tools get a cache for each project in
`~/Library/Caches/threadlane-blood`, or `~/.cache/threadlane-blood` on Linux. You can delete it
when no agent is running.

On Linux, Threadlane has Claude renew its sign-in when that is about to end, because a run
cannot. If Claude has to sign in again, the task says so.

macOS has what this needs. On Linux, install the package `bubblewrap`. Without it, or if the
system does not let it start, Claude and OpenCode do not run and the task says why. Ubuntu
24.04 blocks it until an administrator allows user namespaces for `/usr/bin/bwrap`, with an
AppArmor profile. On Linux these agents also get a temporary folder of their own, which is
gone when they end, and cannot open Unix sockets. A test that needs one, or a tool such as
Docker, does not work inside a run there.

When Claude asks to run a command, **Always allow this command here** also answers later
requests for exactly the same command in this project. For Read, Grep and Glob it covers
the tool, on any file the agent can read. The Approvals tab lists what you
allowed and can remove it. In the terminal, use `threadlane approvals` and
`threadlane approve T-1 --decision 42-r87 --always`.

## Questions and suggestions from agents

An agent that needs a decision stops and asks. Inbox shows its question with the
choices it offers, or choose **Write an answer** to use your own words. In the terminal,
use the command from `threadlane inbox`, for example `threadlane reply T-1 --decision 42-r87 "CSV"`.
Copy the current ID for each approval, decline or answer. If the run changes or stops,
the command expires. Check Inbox again before answering. A reply without an ID
is for a session follow-up when no question is open.
Ordinary choices send text. They cannot
move a session or grant access. Delegated work starts a fresh session on
the same worker and worktree. Only the explicit normal-approvals choice
changes its scope. The other choice continues with existing restrictions.
Use `approve` and `decline` for approval requests. While a question waits,
it does not hold a machine.

An agent can also suggest separate tasks at the end of a run or a chat. Its own task
is done, and Inbox asks once whether to start the suggestions. Tasks suggested by a
task start from its changes.

## Notes for every agent

The **Notes** tab holds what agents should know about a project, one note per line, such
as "Use pnpm, not npm". Each new session reads them. Agents also add notes about what
they learned, and can retire a note that an agent wrote. They cannot remove yours. Each
note shows which task it came from, and you can remove or restore any of them.
A conversation that is already open keeps the notes it started with.

Choose **Every project** to tell agents something wherever they work. A note with a name
is a page: a longer text, such as the steps of a release, that agents open when they need
it. Agents write pages too, and cannot change yours. Each page keeps its last 30 versions.
If the text of a page is only an https address, it becomes a link.

A new session on a task also gets what the last three sessions of that task answered, so
another agent or machine can go on from there.

**Tidy every night** lets an agent put double notes together, retire wrong ones and suggest
rules for things you keep correcting. It can only write notes, it skips quiet days, and a
rule counts only after you choose **Keep**.

Instructions that belong in the repository still work: each CLI reads its own file, such
as `AGENTS.md` or `CLAUDE.md`. In the terminal, use `threadlane notes`.

### Report a Threadlane limitation

Agents, leads and nightly review can add a single optional field to a final
Threadlane block, even alongside a question or a note. Eligible sessions receive
the instructions once. A resumed session can still report a defect. Independent
reviewers, guests, news agents, recovery jobs and publication jobs receive no
reporting instructions or report history, and their reports are ignored.

```json
{"report_threadlane_limitation":"lost-note"}
```

The hub records the observation privately before processing the rest of the reply.
Notes shows the latest run and repeat count. Only the codes `lost-reply`,
`duplicate-launch`, `lost-note` and `stale-inbox` have fixed public wording.
Other descriptions stay private for owner triage. Keep identifying details out
of observations. The next session sees only known codes in `previous_reports`.

On the local desktop, verify the defect and review the generated text in Notes.
Each project has two independent switches, both off initially. Lookup checks
open and closed issues and pull requests in `wheregmis/threadlane`. Automatic
filing also needs lookup and can only create issues there. Neither switch grants
an agent GitHub access. Pausing the project stops new attempts.

The outbox retries failed lookups after 15 minutes. When delivery is uncertain,
it checks for a receipt without repeating the write. Notes shows pending results
and links to filed issues or duplicates. Imported and restored boards require
fresh grants.

## Give agents skills

A skill says how you want one kind of work done: a `SKILL.md` and the files beside it.
Under **Team**, **Skills**, write your own, or take skills from a GitHub folder or a folder
on this computer. You see every file before you add it. Then give a skill to every agent,
or to chosen team members. It works with all four CLIs, on every machine.

Threadlane keeps exactly the files you looked at, so a branch that changes later has no
effect until you look for a newer version and add that. Files that are not text and links
to other files are left out. A run carries up to 512 KB of skills.

```sh
threadlane skills look https://github.com/owner/repo/tree/main/skills
threadlane skills add
threadlane team add Reviewer claude "You check finished work." --skills lint
```

## Give a goal to a lead

In **New task**, describe what you want and choose **Plan with** your agent, or
run `threadlane goal "Ship CSV export" codex`. The lead reads the checkout,
does not change it, and proposes up to 12 tasks, each with an agent and the
tasks it waits for.

- You approve the lead's launch, then the whole plan once in **Inbox**. Its tasks
  start without asking again. Later runs, Claude's tool calls and pull requests
  still ask.
- Declining a plan starts nothing. Reply to the lead to change it.
- When all of its tasks have ended or cannot start, the lead gets their results
  once and tells you what happened. It can propose more tasks, which need a new
  approval.
- Each task's changes stay on its own branch. Nothing is merged for you.

Three consecutive runs of the same goal or lead chat that fail in the same
category pause automatic starts. A generic error with no safe retry counts as
unknown even when the exit code or message changes. Retries within a run
count only once, when the run ends. Success clears the streak. Home shows
one flag with the category, count and first and last failure times. Start
the goal again, message the lead or use **Run now** on its routine to resume.

An external GitHub wait uses the persisted plan and deadline. A fresh observation
that checks ended, a PR closed/merged, a run ended or a release appeared wakes
only that exact waiting run once; a stale or duplicate observation cannot replace
a later plan or skip the owner's deadline. Cancelling an external wait or a parked retry does not complete its task. The observation is information for
the next turn, not a passing check or approval. While waiting, no agent runs.

## Reusable software workflows

For planned durable execution, conditional transitions and a live dependency
graph, see the [workflow execution roadmap](workflow-roadmap.md). These
features are not available merely by creating a workflow today.

A workflow is a versioned template for a goal, a series of named agent stages
and a separate reviewer. In the project's **Workflows** tab choose
**New workflow**. Edit the goal, name, stage titles and instructions, choose
agents or team roles, and add, remove or reorder stages. A vertical timeline
shows the tasks, independent review and your final decision. **Reuse template**
copies an existing workflow's pinned definition without changing it; enter a
new goal. Create makes ordinary dependent tasks but starts no agents.
A saved workflow reserves no work. **Start once** runs its first stage under
normal approvals. To enable automatic copies, choose **Review routine link**
on an unstarted workflow, inspect the routine, repository and stages, then
approve explicitly. Auto mode and text references never create a link.
The card shows intake status and blockers. Each verified issue is keyed by
project, GitHub repository and issue number.

Use **Start next stage** and **Request review** after checking the actual
results, or use the terminal with the same workflow records.

```sh
threadlane workflow template > workflow.json
threadlane workflow template yaml > workflow.yaml
threadlane workflow preview workflow.yaml "Add CSV export"
threadlane workflow create workflow.yaml "Add CSV export"
# Export the pinned template only, not the goal or task results.
threadlane workflow export W-1 yaml > reusable.yaml
threadlane workflow status W-1
threadlane workflow start W-1
# Inspect the build result before the next start. Use the existing task UI or CLI.
threadlane workflow start W-1
# Inspect actual test output and ask a fresh agent to review the inherited work.
threadlane workflow review W-1
threadlane workflow status W-1
```

Replace W-1 with the identifier printed by create. Use `software` instead
of a template filename to use the built-in template. JSON remains supported;
`.yaml` and `.yml` files use the pinned pure Blood YAML parser. In the project's
Workflows tab, **Import template** opens a JSON/YAML file in the existing
visual editor. Enter a new goal and create explicitly; the import itself
never creates tasks or starts agents. **Export YAML** writes only the pinned
template to a new file (existing files are never overwritten). The exported
file is suitable for version control. Neither export includes the goal,
results, credentials, routines, policy or board state.

Version 1 has exactly `version: 1`, `name`, `reviewer` and `stages` (up to
64 ordered entries, each with `title`, `instruction` and `agent`). Ordinary
strings and multiline literal/folded YAML instructions are supported. Quote
values that YAML would treat as numbers, booleans or null. For example:

```yaml
version: 1
name: Release checks
reviewer: Claude
stages:
  - title: Build
    agent: Codex
    instruction: |-
      Implement the goal and run relevant tests.
  - title: Verify
    agent: Codex
    instruction: Check the inherited work and report any failures.
```

Version 2 serializes the bounded parallel inspection graph. It uses the same
top-level fields and adds only `after` (a sequence containing exactly one
earlier zero-based stage index, omitted at the root) and `observe: true`
for read-only observation leaves. Writers form one chain; at least two
observation leaves depend on its final writer. A separate existing
`Reviewer` Team role is the only join. Example:

```yaml
version: 2
name: Parallel inspection
reviewer: Reviewer
stages:
  - title: Build
    agent: Codex
    instruction: Implement the goal and run relevant tests.
  - title: Inspect behavior
    agent: Codex
    instruction: Review behavior without changing files.
    after: [0]
    observe: true
  - title: Inspect regressions
    agent: Codex
    instruction: Look for regressions without changing files.
    after: [0]
    observe: true
```

The graph needs an existing independent Reviewer role and Codex providers or
roles for its read-only observations. The YAML reader rejects unknown/duplicate
fields, aliases, anchors, explicit tags, directives and multi-document files.
This is a template format, not a shell/scheduler/permissions language: triggers,
arbitrary conditions, model or machine overrides, retries and approval policies
are unsupported in both versions. Version 1 still rejects graph dependencies.
Stage agents use the project's existing Team roles and normal
approval/placement rules. The goal and template are copied into the board
at creation, so later repository edits never change an existing workflow.
Invalid templates are rejected before creating tasks. Use a registered
project and a regular UTF-8 template file of at most 64 KiB.

For version 1 each stage depends on the preceding task. Version 2 uses the
explicit validated graph edges; see [parallel inspection workflows](workflow-graph.md).
`start` queues only an eligible unfinished stage using its named agent or team
role, with existing placement rules.
Normal project approvals and worker restrictions still apply. The separate
review uses the existing review action on the last stage's worktree (including
the inherited changes). An edited or archived stage, a project pinned to
another computer, or a rerun of a predecessor that invalidates an existing
downstream worktree stops progression. Create a new workflow in that case.

The owning desktop can opt a single unchanged, linear v1 workflow into
**automatic progression**. Start its first stage yourself. The hub waits for
an exact current completion receipt before queueing the next untouched stage,
and retains its durable wait state across restarts. A receipt pins the inherited
checkout; it is not proof that tests passed or a review is clean. A paused
project or unavailable worker waits; failed, partial or withdrawn attempts
require manual retry. Changed workflow definitions require fresh authorization.
Normal run approvals, worker placement, capacity and quota gates still apply.
Final independent review, publication, merge and release remain manual. Turning
automation off prevents new queue entries, not those already queued. Imported
or recovered copies cannot inherit an automatic progression grant. Exact local
worktree evidence now binds the lifecycle of its Git pointer as well as inode
identity. Older inode-only proofs need fresh stage/review evidence; retained
work is not discarded or automatically replayed. Nothing
launches when previewing or creating; linked boards remain read-only on the
Workflows page; open the board on its owning desktop to opt in.

## Agent-managed project settings

Ask the lead or any of your project's agents to create, update, pause,
resume or remove a routine, or create, update or remove a workflow. The agent
proposes the exact change through a decision card; it cannot run Threadlane's
CLI or change the board database directly. Even in Auto, the hub applies
these requests only after you approve the displayed change. A routine approval
covers its future scheduled lead launches, not permission to publish or
bypass work approvals. A workflow is created without starting any stage.
A workflow that has started is immutable; create a replacement for a new
definition. Removing an inactive workflow archives its tasks and preserves
their run history. Removing a routine keeps its past tasks and runs.
Changes to an item since the proposal, another project's item, or ongoing
work that would be affected require a fresh or different decision.

## Routines

A routine gives a lead the same goal on a schedule. In the project's **Routines** tab,
start from an idea such as **Morning summary**, or choose **New routine**. The dialog asks what
to do, which days and what time, and who does it, and shows when it runs next. Or use the terminal:

```sh
./blood/threadlane routine "weekdays 09:00" codex "List what changed since your last answer."
./blood/threadlane routines
```

- In the terminal, write when it runs as `daily 09:00`, `weekdays 17:30`, `weekends 10:00`,
  `mon,thu 08:00`, `monthly 1 09:00`, `every 30m` or `every 2h`. The shortest interval is
  15 minutes. A month that is too short uses its last day. Times follow this computer's
  time zone, including summer time, or one you add, such as `daily 09:00 Europe/Berlin`.
- If the project is on GitHub, each run gets the open pull requests, with their checks and
  reviews, and the open issues.
- For a goal such as “Propose missing labels for every open issue”, the hub reads
  all pages of open issues and repository labels. The lead gives a reason for
  each proposed addition or explains why an unlabelled issue needs triage.
  Incomplete inventories block proposals. Inbox shows at most ten issues per
  approval. A decline or failure stops the sequence. The next survey can pick
  up outstanding issues, excluding pending requests. Before editing, the worker
  checks that each label still exists and skips closed or already labelled issues.
- When the project's files, Git history, tasks, pull requests and issues are the same as
  at its last run, the routine skips that time and says so. It runs anyway once 12 hours
  have passed, and always with **Run now**.
- A routine uses the model that its team member has in **Team**, also after you change it
  there. In the terminal, `--model` gives a routine a model of its own.
- Change or remove a routine with **Edit**, or change it with
  `threadlane routine edit R-1 "weekdays 10:00" "New text"`. Its history stays.
- Adding a routine approves the launches of its lead, which only reads the
  project. Work it proposes, and Claude's tool calls, still ask in **Inbox**.
- Each run sees its last answer, so it can report what is new. The runs are in
  the routine's task.
- A run that is still going, or waits for an answer, makes the routine skip its
  next times. Times missed while the hub was off or the computer slept lead to
  one run when it is back.
- Removing a routine keeps its task and history. After a restart of the computer,
  routines continue once you open Threadlane.

## Worktrees, changes and pull requests

A task run works in `~/.threadlane-worktrees/<task>` on its own branch,
`threadlane-blood/<task>`, on the machine that runs it. The branch starts at the
newest main branch on `origin`, whatever the checkout has at that moment. If the checkout is on the
main branch and has commits that are not pushed, or there is no `origin`, it starts at the checkout's current
commit. Uncommitted changes are never included. To start somewhere else, set **Tasks start from** under
the new task on the **Tasks** tab, or run `threadlane base develop`, `threadlane base current` for the checkout's
commit, or `threadlane base latest` for the usual start. A single task can override the folder's choice with
`threadlane add "Task" --base latest`, `--base current`, or `--base develop` (a branch, tag or commit).
Use `--base refs/heads/latest` for a local branch literally named `latest`, or `--base origin/latest`
for that branch on origin. Omitting `--base` inherits the folder's choice. Later runs and resumed sessions of the task reuse it. When the run
ends, the worker commits what is left and the task shows the diff. If an agent takes in a newer main branch,
the diff still has only the task's own changes.

**Open draft pull request** asks in the Inbox, then pushes the branch to `origin`
and opens a draft with `gh`, or updates the pull request the branch already
has. For a new draft, edit its public title and summary in the Inbox card;
Threadlane offers safe wording from the author's typed public draft request or
from the exact changed file list, and shows a preview. Unfinished changes are
marked as partial, and nothing is pushed until you approve the exact commit,
branch and target. `gh` must be signed in on the machine that ran the task.

A task-owned draft with a placeholder title or empty body offers **Complete missing draft wording**.
Edit only the missing fields and choose **Review draft repair**. Existing substantive wording is
not included in the write. The worker checks the attached repository, draft state, exact head and
metadata again immediately before editing; if they changed, review the fresh card. This uses an
explicit one-time owner decision, not a standing title grant, and neither pushes nor merges.

If publication reports a conflict with the exact current base, the trusted worker has verified that
both exact commits are available and has stopped before pushing. A normal agent sandbox protects the project's Git
metadata, so asking the agent to fetch, merge or rebase the task branch is not an integration
mechanism. Copying files from a fresh clone does not establish the required Git ancestry. Preserve
the existing author's checkout and unpublished commits. The current recovery is an owner-controlled
Git integration on the original worker, followed by conflict resolution, tests and fresh review of
the resulting commit before a new publication request. Threadlane does not yet perform this
integration for the agent; an intentionally conflicting WIP draft remains a separate explicit
publication choice, not a resolution or merge.

When a task moves to another worker, the original draft stays attached to
its first publishing branch. Check the PR address, branch, old and new commits
and base in the Inbox. The worker verifies the checkout, GitHub access and
remote revisions again after approval. Recover any unpublished work on the
previous worker first. If several drafts could match, publication stops.

If the branches have diverged, merge the original head into the new copy
and request an update again. To propose a separate draft instead, the agent
can include `"replace": 7` in a standalone `pull_request` request, using
the original PR number. The Inbox identifies the draft that will stay open.
This requires a fresh destination branch and separate approval. Upgrade the
hub and workers together to a compatible build.

| Agent | In a worktree |
|---|---|
| Codex | `workspace-write` sandbox |
| Claude | Edits files itself. Each shell command waits in the Inbox |
| OpenCode | Edits and runs commands. Paths outside the worktree are refused |
| Antigravity | Edits and runs commands in its terminal sandbox |

### Owner-approved merge queue

From **Pull requests**, choose **Merge** and confirm the exact repository,
head and base commits, branch, and merge method. The queue survives a hub
restart and retries for up to six hours. It requires the approved checks to
remain reported and pass, required reviews to be approved, all review threads
resolved, and GitHub's merge state to be clean. Changed head or base commits,
conflicts and changed stack targets need a new approval. No agent can create
an intent by calling the queue poller; agent-requested GitHub changes still
ask in the Inbox.

Cancel an intent before its merge is sent. If a request was already sent,
Threadlane checks GitHub to verify the actual merged state before declaring
success. GitHub's merge API atomically protects the head SHA, but does not
provide an expected-base-SHA parameter; Threadlane rechecks the exact base
immediately before sending and never uses a branch-protection override.
Imported spaces do not inherit queued merge approvals.

**Merge policy** is configurable in Pull requests, with a space ceiling and
a per-project choice (or Inherit). Existing spaces retain explicit
owner-approved queueing until configured. Manual disables the queue; use
the Open on GitHub action to merge yourself. Approved queue always needs an
explicit owner card, pinned revisions and at least one named successful
check. Skipped or neutral checks can be nonblocking only alongside a success
and GitHub's clean merge state; failed, pending, cancelled or unknown checks
still prevent a send.

Reviewed low risk is an **evidence-only foundation**. It checks an explicit
trusted GitHub user ID, exact base and head, a bounded low-risk file list and
an exact review statement, and records evidence. Even a valid review does not
authorize a merge: GitHub cannot atomically enforce both the inspected base
and review identity. The candidate is blocked from sending; an explicit
owner-approved queue card remains necessary. No agent can edit these
policies or invoke the merge policy CLI. Changing policy or reviewer retires
prior queued consent; restored spaces inherit neither policy authority nor
reviewer trust.

**Local evidence** is an explicit per-project alternative to waiting for
automatic hosted PR checks. Every project defaults to **Hosted checks** and
other projects are unchanged. The owner chooses **Local evidence** in Pull
requests, or with `threadlane --merge-evidence PROJECT local` (and can return
to `hosted` or inspect all projects with `threadlane --merge-evidence`). In
this mode a fresh PR with no hosted checks can be queued, but before anything
is sent the queue requires a durable record captured from the clean, attached
local checkout whose GitHub origin matches the PR repository. Its HEAD must be
at the exact approved head and must already include the approved base commit.
If the approved base is not included, update the head, refresh the PR and
reapprove before capturing again. Actual `check`, `lint` and relevant `tests` commands must all
pass, and an independent named `Reviewer` run must supply the durable verdict
for that exact head and base on a worker owned by this space (Local or a
registered non-guest worker). The record binds project, repository, checkout,
PR, author, head, base and tree; stale, missing, malformed, failed or fabricated
records and evidence from another target, author or reviewer fail closed.
The owner can capture it with
`threadlane --merge-evidence capture PROJECT PR_URL --check CMD --lint CMD --tests CMD`
(optionally `--cwd` inside the checkout and `--dir` for the project's exact
registered checkout); the verdict must come from the configured authenticated
Reviewer role/run, not a CLI argument. Local evidence never writes or forges GitHub
checks: existing hosted checks, required reviews, every review thread,
mergeability, title/head/base, branch and ruleset gates and the project's
merge permissions remain authoritative. Hosted failures, running checks,
stale and unknown statuses still block. Only explicitly cancelled checks from
a known routine CI are shown as cancelled without a result, separately from
local validation, and may pass only when GitHub reports no required gate
blocking the merge. Policy changes retire prior consent; restored or imported
spaces do not inherit local evidence or its policy.

### Changes on GitHub that agents ask for

An agent can ask to open its draft pull request, comment, open an issue, change labels,
mark a pull request ready, merge or close it, or create a tag. Inbox shows the repository,
the full text and the targets' titles, and one approval covers the whole list. In the
terminal, use `threadlane approve T-1 --decision ID` or `threadlane decline T-1 --decision ID` with the ID from `threadlane inbox`.

- The machine that ran the agent does it, with the `gh` login there. The agent gets no
  access itself, and hears the result only if you tell it.
- A screenshot goes on a pull request as a comment. The image itself is pushed to a small
  branch of its own, `threadlane-assets/…`, and never becomes part of the change.
- An issue can also go to a repository outside the project, such as a library with a bug.
  Inbox says so, and whether that repository is public. The agent has to leave out names,
  folders and task numbers of your project, and anything that looks like a key is refused.
- A merge names its commit and base branch. If either changed after you were asked, it
  is not merged.
- The list is done in order and stops at the first failure. The task shows what was done
  and what was not.
- Chats and leads can ask too, except for a pull request, because they have no branch.

Claude, OpenCode and Antigravity also start with rules that refuse `git push`
and the `gh` commands that change something. Those rules catch the plain
commands. They are not a sandbox.

Chat and a folder that is not a Git checkout run in place and read
only. Antigravity has no read-only switch there and follows its own settings.
Claude's tool calls in Chat each wait for you, in Chat and in the Inbox. Under disk pressure the hub inspects up to four local copies per hour without deleting them. It requires
completed work, no active claims or unfinished dependents, a clean managed checkout
(including ignored files), no open PR and a tip reachable from the current remote
default branch. Offline or uncertain checks keep the copy. Git retains the branch.
Run `threadlane copies preview` for a read-only inspection of checkout eligibility.
The latest inspection records per-copy reasons in `reclaim.json` in the board folder.
**Remove unused** (`threadlane copies clean`) uses the broader manual policy and can
discard ignored files; archival and background cleanup only inspect copies. Stop external writers before explicitly removing copies.

### News from GitHub

While its pull request is open, the hub reads it with your `gh` login every two minutes.
The task shows whether it is a draft and how its checks stand. These things also appear in
the Inbox, once each:

- checks that failed, after all of them have ended. A cancelled check has no result, so it counts neither as
  passed nor as failed, and the line names it
- a conflict with the base branch
- reviews and comments from people with write access to the repository. Others, and most
  bots, are left out, because their words would reach your agent.

**Ask the agent to fix this** continues the agent's session with the news. Look at the
result, then choose **Update pull request** to push it. Until then the task, Home and the Inbox say that
the latest changes are not on GitHub yet, and a conflict stays in the pull request's line until GitHub sees none.
Finished work that never had a pull request waits in Home and the Inbox, too, with **Open draft pull request** and editable title and summary fields. Old `PR T-1` text and `threadlane publish T-1 "TITLE" "SUMMARY"` remain supported for existing scripts.
Nothing is pushed before you approve it, also in Auto. Work that a later task goes on with is that task's to push. A pull
request that someone else opened for a task's branch, such as another task, is tied to it within a few minutes.
**Dismiss** sets the news aside. In a terminal: `threadlane fix T-1` or `threadlane dismiss T-1`.

To hear about any other pull request or issue on github.com, paste its link as a new task and
choose **Follow it**, or run `threadlane follow LINK`. You get what is new after that, and
hear when it is merged or closed. A comment from someone without write access is mentioned,
but not shown.

### Reviews

**Let Claude review it** on a finished task starts a second agent on a copy of the work. The
team member named Reviewer does it, if you have one. When the review is done, **Send to T-1**
hands it to the agent who did the work. An agent that is off in this
project is not asked. For a pull request in the project's own repository,
paste its link as a new task and choose the same button. The agent gets the code, and asks
you before it comments on GitHub. In a terminal: `threadlane review T-1` or
`threadlane review LINK`, and `threadlane fix T-2` to send the review back.

## Run over SSH

A machine's **display name** can contain spaces and mixed case. The **SSH endpoint** is an existing SSH alias, hostname, or `user@address:port`; it is not the display name. Threadlane stores a stable worker ID for new endpoints and preserves previously enrolled IDs. Renaming on Machines or `threadlane machines rename "Old name" "New name"` leaves its checkout mappings, role pins, task history, and native sessions unchanged. CLI `--on` accepts the current display name or stable ID. Endpoint re-binding is deliberately not automatic.

### Sleep and reconnect

The hub compares monotonic and wall-clock observations. After a likely suspend, clock adjustment, or interrupted observation, it waits for ten continuous minutes before admitting background work. A task newly requested by the owner after that wake may start, subject to the usual worker, worktree and approval checks. An offline worker's running ticket remains owned by that worker; a fresh heartbeat on reconnect starts a new observation window. Neither elapsed sleep nor a disconnected worker counts as an agent's silence. This is deliberately conservative on ambiguous long ticks.

The hub, relay and mounted workers also preserve clock observations across process/link restarts and defer unclaimed background tickets until their host remains awake. The ticket carries the original owner-created timestamp only to distinguish new owner work from retries or automation; it grants no tool permissions. Launch approval and local slot waits observe sleep themselves before starting the agent.

An existing relay ticket is reconciled by its original ID. A claimed worker whose process lock is still held is not restarted. A genuinely abandoned claim gets a terminal failure with its existing edits left in the original worktree; it is not automatically replayed. See [Noop's sleep watchdog](https://github.com/huacnlee/noop/blob/03047dcd19ac0cd029234380064183be8319faa1/backend/src/stall.ts) for the motivating maintenance-wake failure mode.

Enrollment and **Update Threadlane there** use the hub's build, not merely the latest GitHub release or a matching version string. The hub checks platform, version, worker protocol and embedded build fingerprint, verifies a signed release or exact trusted successful CI artifact, then transfers the candidate through the pinned SSH connection and checks it can start before atomically replacing the worker. Existing station configuration and in-flight work are preserved; an unfinished remote job blocks replacement. When upgrading from an older release, a queued SSH spool without the current typed intent keeps its original reservation and ticket. The hub does not resend it as new work or infer completion from silence. Matching relay53 workers can inspect or stop an exact already-stored remote ticket by its digest, without creating or launching a job; missing or mismatched evidence remains held. A legacy terminal result is accepted only with a new exact ticket/result digest receipt from the original worker, never a historical claim marker alone. Recovered terminal output is stored for review without executing old action proposals, retries, review approvals or downstream work. The original task remains available for explicit reconciliation; never delete its spool to force an update. A worker that proves the exact same build is not reinstalled; a different build can be updated even if its protocol is compatible. The SSH transport and observed build are shown separately in Machines and the CLI; prior update results retain the hub target and are historical rather than evidence of current compatibility. When both computers use the same platform, the hub can transfer its own stamped executable. A missing or incompatible artifact leaves the previous installation untouched.

For clean development builds, `make build` stamps the exact commit. The normal Ubuntu CI job saves a Linux x86_64 worker for seven days, and a validation-only Blood dispatch can select a different platform (`publish=false`, `worker_target=linux-arm64` or `macos-arm64`); no additional CI runners are added to ordinary checks. The signed stable release still requires all three platform jobs. A dirty development build requires a matching source-tree build on the target platform: run `make build` there (or in your trusted build environment), then `scripts/worker-artifact.sh /absolute/output/dir`, and copy the generated binary and `.sha256` into the hub's selected **Worker updates** folder (or set `THREADLANE_WORKER_ARTIFACTS` for CLI use). Do not select an untrusted folder. Bare `blood build` is unstamped; use `make build` for managed worker installation.

Schema 32 and linked protocol 24 introduced the separation between stable worker IDs and SSH aliases. The current board schema is 39, and the linked-board and worker ticket protocols are 41. Update linked boards and workers together. The Cloudflare relay transport remains separate and does not yet remotely install worker binaries.

Open **Machines** and choose **Add machine**. Pick a computer from your SSH settings or type an address such as
`you@192.168.1.50`, and choose the project. Threadlane then signs in there and

1. shows the computer's key if SSH has not met it before, and asks whether to trust it,
2. installs the verified, exactly compatible worker build there if needed,
3. gets the project into `~/threadlane` there. It clones it from its origin. If that computer may not read it, the
   commits of your current branch are copied over SSH,
4. writes the settings file and says what is left for you, such as signing in to Codex.

In a terminal, in the project's folder: `threadlane machines add build-1`.

It needs an SSH sign-in without a password, so run `ssh-copy-id build-1` once if you have none. The other computer is
a Mac with Apple silicon or Linux, with Git and curl. The app stores the SSH endpoint separately from its display name and durable worker ID; it does not create a Host alias in your SSH configuration. Host-key trust still uses your normal verified known-hosts file.

A machine can have several projects, each in its own folder. Select the machine and choose **Set up … here** for the
next one. Tasks of a project that was not set up there wait or run somewhere else. After `threadlane machines forget
build-1`, the program and folders there stay until you delete them.

The rest of this part is about how it works, and about setting up a worker by hand.

The desktop runs one OpenSSH connection per enrolled worker endpoint. Blood transports prompts,
approval questions, decisions, results and session IDs over that channel.
Each side keeps its own private files. The checkout, agent credentials and
native sessions stay on the worker. Prepare the checkout at the revision
you want before dispatching. The desktop does not copy uncommitted files.

### Recover disk on an owned worker

The hub can inspect old, archived worktree copies on a managed SSH or relay worker.
The worker independently verifies that the project is still mapped, the copy is
registered and belongs to that project, no job holds its worktree lock, the branch
and checkout belong to Threadlane, and Git has no dirty, untracked **or ignored**
files. It checks the current origin's default head and retains work not proven
merged into it. For GitHub repositories, an authenticated open-PR check is also
required. Forks, unknown remote services, stale remote state and unverifiable
pull requests are retained instead of guessed. Plain legacy branches without a
Threadlane ownership marker or recorded review baseline are also retained.
A worker performing or waiting for a benchmark lease defers cleanup.

```sh
threadlane machines cleanup OfficeLinux          # preview only
threadlane machines cleanup OfficeLinux --apply  # check again and remove eligible copies
threadlane machines cleanup OfficeLinux --status # last report, including automatic work
```

Only copies older than seven days belonging to archived tasks or projects are
considered. Live/waiting tasks, resumable sessions and task dependencies are kept.
Reports include retained reasons and estimated space; use `--offset N` for the next
bounded batch if shown. Worktree removal uses Git without force, and leaves the
branch in place. The project checkout is never removed. The hub also checks owned
online workers once an hour and reports eligible copies without deleting them.
Automatic requests use preview even for older workers. Stop external writers before
explicitly applying removal; Git can discard ignored files created after inspection.
Guests are never cleaned.
A busy, disconnected or outdated worker defers/refuses the request. Update both
ends together before using the new cleanup protocol.

### On the worker

Normally the app installs the verified worker itself. For legacy manual setup, build the same stamped source revision for the worker's OS and architecture with `make build`. Install it under the account that will run the agent. From
the repository root, run

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 blood/threadlane "$HOME/.local/bin/threadlane-blood"
```

The name matters: the desktop starts exactly this file. `install.sh` makes it too, beside
the `threadlane` command.

For legacy workers explicitly registered with `THREADLANE_SSH`, create `~/.threadlane-worker.json` on the worker with its stable legacy alias and absolute
checkout path. For example

```json
{"node":"build-1","workspace":"/Users/runner/src/my-app"}
```

That folder then gets the work of every project. A worker that **Add machine** set up also has a `projects` list with a
folder for each.

Choose an alias that starts with a letter or digit and uses letters, digits,
hyphens and underscores. Reserve `Local` for the desktop. Use one alias per
worker account and workspace. Install and sign in to the desired CLI under
that account. The worker takes the PATH of your login shell, so a CLI that
works in a terminal there is found. The SSH login starts the worker automatically. No separate daemon or mount
is required.

### Reusable machines and project placement

Connect a computer once from Machines (choose **No project yet**) or `threadlane machines connect HOST [NAME]`.
Use an existing SSH alias or a direct endpoint. Later select the machine and **Attach project**, or run
`threadlane machines add HOST` from that project's checkout. It finds or clones the corresponding Git repository,
with the existing Git-bundle fallback if the worker cannot reach origin. To use an existing remote folder, provide
`--folder /absolute/path/on/worker`; a Git project must match the repository and a non-Git mapped folder runs read-only.
No project is copied merely by connecting a machine. Detach removes only the local project's assignment (`threadlane
machines detach HOST`); it leaves the machine and remote files intact, and refuses while that project's runs are live.

In Machines, select the project and a worker, then pin all work for the project there or choose any eligible machine.
In **Team → Edit → Machine** assign particular roles to workers for that project; `threadlane machines role MEMBER HOST`
sets it, and `any` restores the project's default. A new task defaults to the role/project route; selecting a machine
in its run options explicitly overrides it. A role pin or project default also applies to the next Chat message; when
the selected role, provider, model or machine changes, its internal session starts fresh in the same conversation.
Cross-worker dependency worktrees must be merged first; automatic delegation retains its existing approval
gates and accepts an owned SSH worker pinned to the project or that role with the project mapped, while never
overriding a different role pin. The visual workflow remains local-only.

**Prefer Linux with Local Mac fallback** is an opt-in setting for a project's Codex role under **Team placement**.
Choose project routing for a new single-repository task without dependencies. A strict project, role or run selection
takes precedence. Verify the same default account, workspace and available quota on both machines before recording
availability in Machines. Owner confirmations expire after five minutes. A fresh roster missing Codex or a confirmed
machine-only CLI outage can select Local Mac. Missing evidence, a busy destination, shared limits and named account
pools hold the run. No provider query or account change is made to find capacity.

After a workspace credit failure, verify restoration with the workspace owner on the reporting machine.
Confirmation alone leaves the shared hold in place. Within five minutes, the owner can explicitly assign
one new task to that same worker under manual approval. No probe runs. Only a later successful Codex turn
on the same worker's default account clears that worker's report. Unknown account scope stays held for review.
The interrupted task stays held. For an eligible original run, the reply box accepts a separate approval bound to
its run ID and commit, followed by new instructions. Use it only after independently checking the handoff and
confirming there were no external actions. The matching clean task branch must already exist in the project's
Local worktree. Threadlane checks it at review and again under the worker lock. A prior publication, missing
checkpoint, uncertain effects or a changed checkout requires manual review. The Linux session stays on Linux.

### On the desktop

Add an alias to `~/.ssh/config`, for example

```sshconfig
Host build-1
    HostName builder.example.com
    User runner
    IdentityFile ~/.ssh/threadlane_builder
    IdentitiesOnly yes
```

Use an existing SSH key authorized for the worker and verify the server's
host key against its known fingerprint. The link uses `/usr/bin/ssh` with
batch mode, strict host verification and agent forwarding disabled.
Use `ProxyJump` in this host entry if the worker is behind a bastion.
For a dedicated worker key, the worker's authorized_keys entry can start
with `restrict,command="/Users/runner/.local/bin/threadlane-blood --relay-stdio build-1"`
before the public key. The worker accepts reviewed tasks for its configured
name and uses its configured checkout. The login shell must keep stdout
clear for the protocol.

Before restricting a key to the relay command, confirm that the machine
can run the desired CLI. For example, run `ssh -T build-1 'bash -lic "codex --version"'`.
The Machines page detects CLI executables. A missing interpreter or expired
login will show up when the task starts.

From the desktop repository root

```sh
THREADLANE_SSH=build-1 make run
```

Open **Machines** to see the SSH worker's advertised agents. Choose it,
open a task, select the agent, and click **Run task**. Review the destination
and prompt in **Inbox**. A resumed session returns to the same SSH alias.
Use `THREADLANE_SSH=build-1,build-2` to connect more machines. Keep labels
unique across transports. An SSH alias takes precedence over a mounted worker
with the same name.

For connection diagnostics, close the desktop and run
`./blood/threadlane --connect build-1` in a terminal. This runs the link in
the foreground and shows SSH errors. Use an absolute `THREADLANE_SSH_CONFIG`
to select a separate SSH config. By default, each end uses its own home
directory. `THREADLANE_RELAY_HOME` selects a different absolute base on that
end for the worker config and relay data.

### Update the worker from the desktop

Select the machine in **Machines** and choose **Update Threadlane there**, or run
`threadlane machines update build-1`. The worker downloads the newest release itself,
checks its signature and replaces its own program, as in Settings. The two versions do
not have to match for this. Agents that run there go on. If the worker's version does
not fit yours, the machine says so instead of **Offline**. An SSH key that may only start
the relay cannot update. Run `install.sh` there instead.

### Someone else's computer

A machine over SSH that is not yours can be a guest: **Make it a guest** in **Machines**,
or `threadlane machines guest build-1` in the project's folder. A guest

- works for that one project, and only on tasks that you send to it yourself. A project that
  always runs there counts as that
- gets no plans and no chats
- does not get your notes and pages, the ones agents kept, your skills, or the list of other tasks. It does get
  the task, its team member's instructions and the tasks that its text names, such as T-7
- cannot add or remove notes. Its answers are marked as information from outside when
  another agent reads them.

The guest's owner can read everything you send there, and can change what comes back, so
read a guest's changes before you use them. Your computer connects to the guest, never the
other way around. `threadlane machines own build-1` ends it.

### Disconnects and data

The app checks advertised agents every five seconds. A link reconnects after
a dropped SSH connection. A detached task continues on the worker. The worker
keeps its ticket and claim under `~/.threadlane-jobs` and returns the same
pending question or final result when the desktop reconnects. The desktop
uses `~/.threadlane-links/<alias>` and acknowledges the result after the
local write succeeds. Keep both directories private and outside the agent
checkout. A lost acknowledgement can leave a completed job on the worker.
Do not clear a claim to retry a running job. If a claimed process dies, check
the checkout before starting another run.

This version uses a Blood JSON protocol over SSH with a 1 MiB frame limit.
Build both ends from the same revision, since a link refuses another protocol
version. It connects Blood peers. Rust iroh clients and pairing codes use a different
protocol.

## Optional shared-directory workers

Build the native app on each machine with `make build`, from the same revision. A
worker with another protocol version shows as not connected. Mount the same private
directory on the desktop and the workers. Use a filesystem with atomic directory
creation and rename, including visibility of hidden entries. Give participating
processes access to each other's private job directories, for example by using
the same mapped user. Only trusted machines and users should be able to write
here. Tickets, approval decisions and results are plain files, and the worker
trusts the directory. Keep it outside the checkout.

On the worker, run from the repository root

```sh
export THREADLANE_POOL=/mnt/threadlane
export THREADLANE_WORKSPACE=/absolute/path/to/worker/checkout
./blood/threadlane --serve build-1
```

On the desktop, run from the repository root

```sh
export THREADLANE_POOL=/Volumes/threadlane
export THREADLANE_WORKERS=build-1
make run
```

Use comma-separated names for additional workers. Choose a unique label per
machine using letters, digits, underscores or hyphens. Local is reserved.
Each worker discovers installed CLIs at startup and advertises them every
five seconds while idle. Restart it after adding a CLI. **Machines** selects
the next target. **Run on first available machine** tries Local then each
configured worker in order, skipping busy machines and stale advertisements.
The hub gives each of these workers one job at a time. A shared ticket can be claimed once.
A queued task stays with its target when a worker goes offline. A crashed
worker's claimed job is never automatically replayed.

Update every worker when you update the desktop. Each worker uses its own checkout. File changes stay on that machine.
For workers without a shared filesystem, use the SSH setup above.

## The hub

A background process, the hub, starts queued runs, collects results and passes
on your answers. The desktop and the terminal commands start it when needed. It
keeps going when the window closes, and there is one per account.

- After a restart, the hub starts when you open Threadlane. To start it at login,
  so routines continue, turn on **Start at login** in Settings, or run
  `threadlane hub login on`. It remembers the program's location and your current
  PATH, so turn it off and on again after you move either. This works on macOS and on
  Linux with systemd. There, `loginctl enable-linger` makes it start with the computer,
  before you log in. A machine that is only a worker over SSH needs no hub.
- Runs queue instead of being refused. This computer runs two agents at a time, and a
  machine over SSH one. Choose 1 to 8 in **Machines**, or up to 16 with
  `threadlane machines slots Local 3`. Every question shows in the Inbox at once, and
  approved runs take turns. A verified prelaunch approval question holds no physical slot; runtime tool questions and unknown claims stay conservative. Role limits still count their own outstanding work. One that waits for its turn stays **Approved**, counts as queued
  and says why it waits. It turns **Running** when its agent starts. A machine over SSH does
  not say that it is full, only that the agent has not started. A machine that shares a
  folder always runs one. An offline stop remains unconfirmed; its exact ticket and stop request are preserved until the original worker reports a terminal result. No new run is inferred from silence.
  After approval and the account check, workers register for a slot on the computer.
  The earliest eligible request goes first, even across spaces and hub restarts.
  Local waits show the occupied slots and effective limit, a hold such as a benchmark,
  or how many eligible requests are ahead. A paused worker or one that cannot
  use the available slot lets other work through. A worker that stops checking
  for five seconds no longer holds up others. Running agents keep their slots.
- **Pause** a machine in **Machines**, or with `threadlane machines pause NAME`. What
  runs there goes on, and nothing new starts until you resume it.
- With more than one machine, **Always run here** keeps a project's work on one of them.
  A machine you pick for a run still wins. In the terminal: `threadlane machines home NAME`.
- A Mac does not go to sleep by itself while an agent works. Turn that off in Settings
  or with `threadlane awake off`. Closing the lid still puts it to sleep.
- A task added with `--after` starts when the tasks it names are done, and its
  branch includes their changes if they ran on the same machine. If those changes
  conflict, the run ends as **Workspace failed** and names the branch.
- **Stop** ends an agent and the commands it started. Its edits stay in the
  worktree, and you can resume or run the task again. If an SSH machine does not
  answer within 30 seconds, the run is marked stopped but may still be running.
- A stopped hub does not stop agents. The next one collects their results. After
  a rebuild, the hub restarts itself from the new build.
- A run whose worker dies is marked **Worker stopped** and is not repeated.

## Terminal commands

```sh
./blood/threadlane add "Fix the export"
./blood/threadlane add "Test the export" --after T-1
./blood/threadlane run T-1 codex
./blood/threadlane inbox
./blood/threadlane approve T-1 --decision 42-r87  # use the ID from inbox
./blood/threadlane wait T-1
```

`threadlane help` lists all of them. They use the same tasks and Inbox as the
desktop, so a run started here also waits for approval. `threadlane stop T-1`
ends a run.

## Move over from the Rust app

`threadlane import` lists the projects in `~/.config/threadlane/spaces`. In the
folder where a project's work should happen, run
`threadlane import SPACE PROJECT`. SPACE can also be an absolute path to a folder
that has `hub.db`. The Rust app may be running: its files are only read, from a
private copy that is deleted afterwards.

The command previews changes. Stop here to cancel. To import, repeat it with
`--apply`. For example, preview your choices with
`threadlane import SPACE PROJECT --preview task-8=skip role-2=rename:ShopDev`,
then replace `--preview` with `--apply`. Applying also copies project memory.

The importer tracks Rust IDs by source folder and destination project. Keep the
source folder stable. An existing task with matching text and no import history
is ambiguous. Choose `task-8=create` for a separate copy or `task-8=skip` to
remember a skip. Local edits stay in place. Use `task-8=restore` to bring back
a skipped or deleted item. The same choices work for `routine-4`.

Re-importing memory also preserves your local edits: the preview lists each
changed memory file and leaves the local copy in place. To replace one from
Rust after reviewing the preview, pass its exact choice shown there, for
example `memory-notes/INDEX.md=replace`. The previous local copy is saved in
the reported `memory-history` folder under `replaced` before the file is
written. Files that already match are not rewritten.

It brings over:

- The team, with each agent's instructions, model and first other CLI as backup.
  Spaces in names become `-`.
- Tasks. Finished ones keep their result, and the others wait until you run them.
  Archived and cancelled ones go into the archive. A session or worktree does not come along.
- Repeating routines, paused, because the Rust app may still run them. Read each
  one before `threadlane routine resume R-1`: its text can name tools that only
  the Rust app has. Each keeps its time zone.
- Project and space instructions, as your notes. Notes that agents kept become
  files under the destination space’s `memory` directory. Sandboxed runs get
  read access to the project folder for imported notes. Shared source notes
  are copied into that project too. Reimport to populate the scoped location.
  Review previous copies separately before removing them.
- Open the reported `memory-history` archive locally. Each JSON array contains
  the source path, content and deletion flag in that order. Sort by numeric ID
  before the first dash. To recover a revision with flag "0", save its decoded
  content to a fresh local file, review the diff and back up the current file
  before replacing it. Treat paths in the archive as labels only.

Compare the ordered Rust CLIs and models with the Blood role. The preview
lists omitted fallbacks and models. If two names normalize to the same role,
choose `role-2=keep` to use that existing role, `role-2=rename:ShopDev` to
create another, `role-2=map:Engineer` to select an existing member, or
`role-2=skip`. Repeat imports remember these decisions for the source space.
Use `role-2=restore` for a deleted role. Results and routines that need an
unresolved role wait for a mapping. Imported permissions stay disabled.

## Data and recovery

`threadlane check` reads through the whole database and looks at the hub, the disk and your
machines. It says what is wrong, and ends with an error if anything is.

Projects, tasks, runs, answers and machines are in a SQLite database,
`~/.threadlane-blood/threadlane.db`, in plain text and in a folder only your
account can open. Set `THREADLANE_BLOOD_HOME` to an absolute path for a separate
board. The first start copies `~/.threadlane-blood.json` from earlier builds and
leaves that file alone. A build refuses a database that a newer one has changed.

`THREADLANE_SSH`, `THREADLANE_POOL` and `THREADLANE_WORKERS` add machines, which
stay known after that. Remove one with `threadlane machines forget NAME`; an open
SSH link closes when the hub next restarts. An agent has two hours per
run, or 1 to 24 if you change **Longest run** in Settings or use `threadlane hours 4`.
Its captured output is limited to 16 MiB.

Run `make test`, `make check` and `make build` from the repository root.

## CI and releases

Blood runs full Ubuntu x86-64 validation daily at 08:23 UTC on the default branch (main).
PRs, pushes and merge groups do not trigger Blood. Ordinary PRs require no hosted status
check. Main retains deletion and force-push protection.

Validate the exact PR head in a clean checkout. Record the head SHA and current main SHA.
From the repository root, use the compiler pinned in `workspace.blood` (0.0.28), export
`BLOOD_NO_VERDICT_CACHE=1` and run `blood check`, `blood lint` and `blood test`.
Run impacted native worker tests on matching platforms and attach results to the PR.
Obtain independent review of the exact head against current main. Refresh evidence
when the comparison changes. Bot checks and quota notices never count as approval.

Manual runs also cover Linux ARM64 and macOS ARM64. To validate all three without publishing, use `gh workflow run blood.yml --ref main -f publish=false` (or select a branch in the
Actions UI). Every actual release still checks all platforms before signing. Blood checks restore
only compatible dependency and native-object caches; successful main builds warm them.
Whenever the compiler is needed it is downloaded and checksum-verified, dependencies are
verified, tests execute without verdict caching, and no release binaries or signing
material are cached.

### Validation caches and temporary files

`make check`, `make test`, `make build`, `scripts/build-ios.sh`, and
`scripts/reviewer-evidence.py` route Blood through `scripts/blood_cache.py`. Its cache container is
owned with mode 0700 and an ownership marker under
`~/Library/Caches/threadlane-blood/validation` on macOS and
`${XDG_CACHE_HOME:-$HOME/.cache}/threadlane-blood/validation` elsewhere, never inside a checkout
or a shared temporary directory. Compatible checkouts reuse its object and package caches, and
the helper runs the official `blood cache prune --max-gb 4` after each command, including after
a failed or interrupted validation. `make prune-cache` runs that prune directly. The CI runner
keeps its separate `$RUNNER_TEMP` cache bounded to 1 GiB.

`python3 -B scripts/blood_cache.py clean-abandoned --allow-root DIR` removes only verified
Blood workspace stores under an explicit cache whose recorded origin checkout is gone and whose
canonical path is under a verified allowed root; active stores (held by a Blood workspace lock),
unknown files, worktrees, patches, logs, credentials and unrelated directories stay untouched.
Cleanup fails closed on missing or unreadable roots, inaccessible/EIO path probes, symlinked
cache parents, and any path that resolves outside an allowed root, then revalidates under the
workspace lock immediately before touching the store, including directory device and inode
identities. Only entries matching observed Blood 0.0.27/0.0.28 generated store layouts are removed.
Unexpected files, directories, links or a concurrently replaced store are preserved by restoring
the store or leaving it in the private `.threadlane-quarantine` directory instead of recursively
deleting it. Locks coordinate with Blood; they are not a guarantee against arbitrary
uncoordinated filesystem writers. Automatic sweeps require a previously observed live origin for
that exact store and root; unknown or legacy origins are retained, including when a mount/root is
replaced or unavailable.
The official bounded prune still runs. For explicit `clean-abandoned` on older stores, confirm
that the intended source volume is mounted and use `--dry-run` first. Use `--cache DIR` for an older
explicit cache such as `/private/tmp/blood-cache-501`. Task worktrees and branches are reclaimed
only by Threadlane's own cleanup, not by this cache helper.

For isolated compiler validation, run from the workspace root:
`python3 -B scripts/blood_cache.py run --scratch-db -- blood test ...`.
This creates one private compiler database under the managed cache, removes it after
the command exits (including failure or forwarded interruption) and its compiler lease
has closed. A live orphan or lingering compiler descendant retains that lease; stale
owned stores are reclaimed on later runs without touching active or unknown entries. Do not use a
new raw temporary `--db` directory for each check. Direct agent sessions also receive
a default cache budget when no explicit budget is configured; they keep their chosen
cache paths and explicit environment policy.

Scripts create disposable fixtures inside an explicitly owned directory and remove them from
their `EXIT`/`finally` path on failure or interruption. Preserve reviewer evidence under its
requested directory outside both worktrees and caches; do not bury it in a disposable temp path.

## Releases

`gh workflow run blood.yml --ref main -f publish=true` tests `main` on every platform. If all of it passes, the
workflow signs the builds and publishes them as the latest release on GitHub, with a tag such as `v0.2.0`.
Merging alone publishes nothing. The workflow also updates the `blood` prerelease, the only place where
the beta, 0.1.0, looks for updates.

Each archive is there twice. Version 0.2.0 and earlier look for files with `Threadlane-Blood` in their
names, so the workflow also publishes those, with a manifest of their own.

The Rust app looks at the latest release too. Each release therefore carries the signed update file of
v0.1.84, its last version, so that it stays there and shows no error.

Each release needs a new version. Change it in both `package.blood` and `updates.blood`, and
update `RELEASE.md` with merged fixes, then get review and merge first. Check tags, drafts,
stable releases and the archives on `blood`. Treat 0.2.2 as spent. Its signed beta update
and three archives were exposed by [run 52557101019](https://github.com/wheregmis/threadlane/actions/runs/52557101019).
Never replace them with a rebuild or rerun that job.

### Publication and recovery

Validate the exact reviewed main commit with publishing disabled on all three platforms.
Check upgrade from an existing installation, preservation of hub tasks and saved decisions,
and enrollment, reconnect and task execution on both Linux worker architectures.
Obtain separate release approval. Keep main still through publication. A stale target with
different workflow files can trigger a [GitHub authorization failure](https://docs.github.com/en/rest/releases/releases#create-a-release)
even with contents write. If main moves, stop and validate the new head. Never retarget a
build, change credentials or relax a rule to retry.

The job checks for conflicts and saves the old beta pair before creating stable. It checks
the published tag SHA, latest release and all twelve asset digests before mirroring to
`blood`. Only the two unversioned beta pointers may be replaced. GitHub cannot update
them atomically. Clients reject mismatches. The job attempts to restore the saved pair
on an upload error, but interruption or a second failure may require repair.

After any failure, stop other dispatches and inspect the run, tags, drafts, latest and
`blood` before requesting an approved recovery.

- No tag, draft or exposure on either channel? Resolve the failure and revalidate main.
  For a 403 compare the target and default branch workflows, then check rules and audit
  evidence with the owner if still unexplained.
- A tag or draft exists without a complete stable release? Stop for owner review of the SHA and exact uploaded bytes.
  Do not delete, move, clobber or assume that a failed command made no changes.
- Stable succeeded but the mirror failed? Verify latest and its tag against the approved
  SHA. Verify both manifest signatures against the pinned update key, all six archive
  hashes and the unchanged v0.1.84 Rust pair. After approval, retry the release job
  at the same main SHA. When latest already matches the version and tag SHA, the job
  downloads all twelve stable files and verifies their digests. It skips identical beta
  archives and uploads missing ones individually from stable, ignoring rebuilt bytes.
  A conflicting or incomplete archive stops recovery before any uploads. After checking
  all three remote digests it updates the signature and manifest last. A complete mirror
  needs no writes. If either pointer is missing, stop for owner-assisted repair. Verify both channels by downloading again. If an
  archive conflicts, provenance is uncertain or latest has moved, stop for review and
  use a fresh patch for changed content. Never rebuild to repair an exposed version.


### Decisions when an agent is blocked

All agents should finish the preparation they can do and then ask a specific
question rather than claim completion or leave the person a terminal command.
A reply with `{"ask":"…","owner":true,"options":["…","…"]}` becomes an
owner-only Inbox card. An answer resumes the task in its existing permissions.
Factual clarifications can still be answered by a project's lead. Answering a
card does not grant new permissions to tools, scripts or external services.

A delegated work agent on an owned worktree can add `"interactive":true` to ask
to continue that exact worktree as an ordinary run with normal project
approvals. Threadlane presents its own fixed choices and verifies the same
machine/worktree before applying an explicit answer. It never reuses the
delegated session, changes the project, or grants a blanket exemption from
action gates. If the original worktree or one of its linked copies is missing,
the worker fails without creating a replacement. The current worker ticket and linked-board protocols are both 41; upgrade linked peers together. Read-only reviews and guest machines cannot request a handoff.

This follows [Noop's decision workflow](https://github.com/huacnlee/noop/blob/03047dc/backend/src/runner.ts)
(preparation first; pause and resume by decision) without copying its
[task-wide gate override](https://github.com/huacnlee/noop/blob/03047dc/backend/src/gates.ts).
Threadlane keeps typed GitHub and app approval forms and the worker's hard
isolation rules.

### Worker capacity

Machines shows the configured maximum and the effective capacity, plus the last resource reading. Local hubs and managed SSH/relay workers periodically sample CPU use, logical CPUs, available memory and free disk. A worker with missing or stale telemetry admits only one agent (or stays stopped after a known hard pressure stop). Free space below 2 GB or available memory below 750 MB stops new agent starts; other pressure reduces admission. Capacity increases only after two healthy samples when recovering from pressure. Existing agents are never killed to reduce capacity. Local spaces share the physical agent-slot locks, including when the effective limit shrinks. The displayed limits govern Threadlane agent admission, not all other programs or compiler jobs on a host.

Worker routing adds detected platform (macOS/Linux, architecture, iOS SDK when present) and native tool capabilities to worker health. In Machines, set owner tags and Low/Normal/High priority; tags must be referenced with `tag:` and never replace detected platform/tool facts. Customize a task's run to set comma-separated hard requirements, an optional preferred worker and Light/Heavy classification. Hard requirements, project mappings, role/project pins, approved worktree locality and session affinity remain mandatory; a busy or stale preferred worker never overrides an eligible worker. A Lead may propose `required`, `prefer` and `heavy` in a task step, but routing changes go to the owner decision card rather than autonomous dispatch. Requirements persist by task ID. All ordinary approval and sandbox rules still apply.

### Build parallelism

Interactive machines reserve half their logical CPUs for foreground work; unattended machines reserve one core. Build defaults divide remaining CPU and estimated available RAM among the owner's configured maximum agent slots, with conservative one-job fallback for unavailable/high-pressure readings. Light runs cap fan-out at two jobs; heavy runs can use a larger share. Cargo, Rust tests, Make, CMake/CTest, Go and uv receive the corresponding environment defaults inside the existing agent sandbox. Owners can select Agent defaults instead; explicit tool flags (e.g. `cargo build -j2` or `make -j2`) can override these defaults. This is coordinated fan-out, not a hard process/CPU quota; actual speed depends on the build. Use `scripts/benchmark-worker-budgets.sh` for an isolated competing-build comparison.

### Benchmark measurement windows

Prepare and build using regular task slots. On an owned worker, run `threadlane benchmark 60 -- ./target/release/my-benchmark` to reserve a short measurement window. It stops new Threadlane agent admission across this account's local spaces and worker transports, lets active agents finish (up to five minutes), then runs the literal command with a maximum measurement duration of 120 seconds. The measured elapsed time excludes the drain wait. Machines reports the drain and measurement states, and ordinary admission resumes on completion, timeout or release of the OS lock; stale state text never blocks work. No processes are suspended or signalled by a guessed PID. This is isolation from other Threadlane agent launches, not OS-wide isolation from unrelated apps, external builds or owner-approved GitHub operations. The owner executes the benchmark directly on the worker: Lead, guest and linked-board arbitrary command dispatch are deliberately unsupported.

### Stalled-task decisions

The hub periodically classifies the queue without a model call. Already answered questions and completed dependencies continue through the existing answer-delivery and dispatch paths. Unavailable worker, failed dependency, provider login/failure, and observed running silence are grouped by cause *within a single project*. Routine timers, unresolved owner questions, capacity waits and fresh reconnects are not stalls. A card lists the exact affected attempts and original worktrees. Acknowledging keeps existing scheduler behavior; the optional cancellation choice acts only on the exact still-queued attempts. A changed attempt withdraws the previous card, so old replies cannot affect new work. Sessions stay on their original worker and uncertain terminal effects are never automatically replayed. See [Noop's supervisor](https://github.com/huacnlee/noop/blob/03047dcd19ac0cd029234380064183be8319faa1/backend/src/supervisor.ts).

### Scheduled routine results

Scheduled checks can report an exact unchanged result without adding a new-result badge or a completion toast. The first check and recovery after a failure or blocker remain visible; text merely saying "no change" is not suppressed. A blocked or failed run and any owner question still surface. Exact repeated non-action blockers coalesce their completion notifications but remain in history. Open the routine's task or run `threadlane routine history R-1` to inspect every completed result, including silent checks and recorded usage. The routine card's notification control or `threadlane routine notify R-1 all` switches back to every scheduled result. Manual tasks and **Run now** retain their ordinary behavior.

The Usage page also shows the last two completed local Monday–Sunday weeks. The weekly digest counts first completed ordinary tasks and reviews, rework, retries, failures and blocker/decision outcomes without another model call. Waits use complete transition histories only; provider-reported API-equivalent estimates are not bills; actual subscription charges and paid API bills are not recorded. Missing data is labeled. Usage is attributed to the last recorded turn, as in Usage. Deleted tasks no longer have enough detail to count as a delivery or review; their recorded usage and timings remain. `threadlane usage digest` reports the current space; add `project` to restrict it to the current folder's project. Enable the optional once-weekly notification with the Usage control or `threadlane usage digest notify on`; it observes quiet hours, does not alert for an empty completed week and opens Usage. The app computes each calendar boundary in local time, including daylight-saving changes.

### Paired reviewer evidence

When an independent reviewer reports environment-dependent failures, use two
clean worktrees with the exact base and candidate commits, the same pinned
compiler and the same existing reviewer permissions. For example:

```
python3 scripts/reviewer-evidence.py --base /work/base --head /work/head \
  --blood /tools/blood --out /work/reviewer-evidence
```

Add `-k 'exact test name'` to reproduce a specific failure on both commits.
The evidence records revisions, compiler version, exact command, capability
probes and separate unmodified stdout/stderr and exit codes. Preserve those
files securely, not in the release artifacts. Compare named diagnostics, not
just counts. Identical failures may indicate an environment constraint, but
are not passes; a candidate-only failure needs investigation. A timeout or
interrupted run is incomplete. Do not grant a reviewer wider permissions or
waive required native checks to get a green result. Compare with exact-head
executed CI steps and obtain all missing release validation before publishing.

#### Retrying a hosted runner that did not start

When a workflow reports that a job ended before any steps ran, the agent can ask
for `retry_job` with the workflow run ID (`number`), full `at` commit SHA, and
`args` containing the numeric job ID and run attempt as strings. The owner sees
this exact identity. Threadlane verifies explicitly empty steps and a failed or
cancelled completed job before asking and again before sending GitHub's single-job
rerun request. The run must still point at its current branch head in the same repository; fork retries require owner-managed handling. A new attempt needs a new approval; uncertain delivery is reserved and must
be reconciled on GitHub, not blindly retried. GitHub may also run dependent jobs,
including publication, so approve only with that intent. This is not permission
to mark checks passed or a release gate satisfied. A retry request is not a result.

### Explicit report format preferences (practice judge)

This pilot starts in shadow mode. The agent may ask one owner question with
`preference: "report-format"`, a stable `report` identifier, the full source
`evidence` SHA (40 or 64 lowercase hex digits), and at least two distinct
formats from CSV, JSON, Markdown, PDF, Plain text. Changed evidence, choices,
project, worker, agent, role, model or routing policy mean no citation match.
Only ordinary local work qualifies; permissions and other actions never do.
The owner sees the question once and answers it normally. `threadlane judge`
lists eligible decision IDs; `threadlane judge remember ID` explicitly saves
that answer for evaluation and `threadlane judge revoke ID` retires it. A
conflicting subsequent answer retires the old citation even if it is not
saved; old superseded decisions cannot be remembered again. A restored board
has no active preferences or shadow records. Hidden predictions are evaluated
only after the person answers; the same scope and citation count once.

After five exact cited agreements on different evidence revisions and zero
incorrect matches in the same report family with unchanged routing and choices,
`threadlane judge suggest ID` opts in to a **display-only** report-format hint
on the owner question card. `threadlane judge shadow ID` switches it off without
forgetting the preference. Revocation, correction, a stale citation, changed
scope or an incorrect match immediately hides the suggestion. The person still
chooses a reply in suggestion mode. A prediction must never act as approval;
explicit automatic format-only execution is described below.
The judge never reuses a one-time decision or bypasses a gated action.

#### Explicit automatic report-format execution

`threadlane judge automatic ID` is separate from remembering a citation or
showing a hint. It requires the same five distinct evidence agreements and zero
incorrect matches, an active direct-owner citation, and an independently
permitted launch policy. It never changes the project's approval mode.
Only an ordinary owned local task that already began and is waiting on one
canonical format-only owner question ("Which report format?", "What report
format should I use?", or "Choose the report format for REPORT.") qualifies.
Exact evidence, choices, role, worker, project and policy scope must still
match; a competing question, altered revision, stale receipt, pause, revoked
citation or changed ceiling leaves the question with the owner. A valid
response records an automatic decision with citation and revision and queues a
fresh same-worktree continuation, **without preapproving it**. The exact launch
request is independently checked against existing launch policy and the receipt
again before it is delivered. It grants no tool, GitHub write, publication,
credential, security, or irreversible-action permission. A changed authority
before launch prevents automatic execution. `judge shadow ID` or `judge revoke
ID` retires the opt-in; a contradictory owner answer also retires it. Restored
boards do not inherit grants or unconsumed automatic execution receipts.

### Bounded verification pilot

The test-only `verify` dependency is pinned to the same Blood v0.0.28 release
as the compiler, and has no runtime capability grant. Run the pure pilot with:

```sh
BLOOD_NO_VERDICT_CACHE=1 python3 -B scripts/blood_cache.py run --scratch-db -- blood test --tag verification --slowest 10
```

The budget property uses campaign seed 494 and 200 trials over valid configured
limits and host/resource inputs. It checks cap, pressure, minimum-one fallback,
resource and monotonicity invariants against the actual budget function. The
retry proof explores all 2,048 combinations (11,264 edges) of a fixed deed's
independent identity/status/step guards; the job-report proof explores 128
status/conclusion/step-presence combinations (127 edges). Both require
`Proof.Proved` with exact state/edge counts and catch a deliberate test-side
mutant; `Bounded`, `Sampled` or `Unknown` cannot satisfy the finite proof.
This is a proof of these **bounded input domains through the production
functions**, not of GitHub delivery, SQLite transactions, worker execution or
the entire application. A failed property emits an in-process replay token: add
it as `replay:` or `regress:` to the `verify.property` options to reproduce it.
The finite proofs are deterministic, without a randomized seed.

The retry proof replaces overlapping individual stale/failed-guard permutations
in the old fixture. Keep the positive and malformed JSON checks, exact rendered
message regressions, budget examples, and all real host, fake-gh, SSH, SQLite,
FFI, installer and safety checks. Do not use a model verdict to waive those.
The regular full merge/main/release test suite still runs all these tests with
verdict caching disabled.


### Comparing Rust standing permissions

Use `threadlane import SPACE PROJECT --preview-rules` on the owning hub in the
mapped Blood project. It is read-only and never grants permissions. Confirm only
one eligible exact candidate with its printed `--confirm-rule ID TOKEN`. The
only supported mapping is an active Rust tier-2 repository-only comment rule
from an effective Assisted or Autonomous binding, for a confirmed matching
role/provider and attached GitHub repository. All other
rules remain inactive. The grant only covers ordinary task-lane comments by that
role, never the whole project, other providers, raw gh, merge or release. Remove
it in Approvals; changing/deleting the role, revoking comment scope, or importing
a board copy retires it.

### Native agent GitHub attribution

Threadlane adds a visible attribution footer to new native agent-authored draft descriptions, comments and review feedback before the approval preview. It uses the completed worker's recorded launcher and model (including supported OpenCode provider/model names) and the verified github.com publisher when known. If that account was not verified, the footer says so; an approved verified publisher must still match when the worker writes. The same author evidence is used if you subsequently approve an agent's generated draft wording from Inbox. A supported body update to an agent pull request with durable native creation evidence also freezes the current author, model and verified publisher into one trailing footer before approval; provenance requires a completed single-deed attributed publication plan and its exact single creation-only result from a successful native `gh pr create` for that repository and number, not an existing-draft update, mixed read/update batch, multi-target/ambiguous output, adopted/followed/manual or unattributed link, or legacy receipt. Supplied, spoofed or duplicate footers are rejected, and title-only edits, owner-only missing-field repairs, outside-project privacy-preserving reports, and existing/manual or third-party posts are not re-signed or rewritten. A direct GitHub CLI action outside Threadlane is not a native Threadlane publication. Hub and worker relay 48 carry the trusted execution evidence.

### Owner-local Mac release, when the hosted Mac runner is unavailable

The normal all-platform Blood release remains unchanged. The alternative path
trusts a **local build performed by the repository owner** as local Mac evidence;
it does not claim GitHub hosted Mac attestation. Both Linux builds still have
to pass on GitHub for the exact same, current, reviewed main commit. Only the
normal GitHub signing secrets publish the stable release and Blood mirror.
Nothing moves those credentials to the Mac.

1. Clone the canonical repository into a fresh disposable checkout on Apple
   silicon, check out the reviewed current main SHA, and have Xcode, Python 3,
   GitHub CLI authenticated as the repository owner, and minisign available.
   Obtain the official Blood 0.0.28 macos-arm64 tar.gz from the pinned release
   URL in the Blood workflow. The helper checks its exact SHA-256, extracts
   into a private temporary directory, uses a private non-temp HOME, and runs
   all existing Mac package/installer/worker gates including the full native
   suite with cached verdicts disabled. It also safely unpacks both locally built
   archives and runs native deep strict Apple signature validation. It never uses the default Blood on
   PATH or the actual board. Use an output directory outside the checkout:

   ```sh
   python3 -B scripts/prepare-local-mac-release.py \
     --blood-archive /absolute/path/blood-0.0.28-macos-arm64.tar.gz \
     --output /absolute/private/path/local-mac-package
   ```

   If minisign is not on the standard Mac tool path, add
   `--minisign /absolute/path/to/already-verified/minisign`. Only that literal
   owner-trusted executable is linked into the private test PATH; no system
   installation or global PATH change is made.

   A failed check leaves logs, not a successful receipt. The public Mac
   package uses the regular ad-hoc signature. Review the logs and the three
   local SHA-256 values printed by the helper. This is owner-supplied evidence,
   not hardware or hosted CI attestation.

2. In parallel, manually dispatch the normal Blood workflow on main with
   `publish=false`, `local_mac_stage=true`:

   ```sh
   gh workflow run blood.yml --repo wheregmis/threadlane --ref main \
     -f publish=false -f local_mac_stage=true
   ```

   Wait for both Linux jobs and the workflow to succeed. Record that **new**
   first-attempt run ID. Do not use an old run or rerun; the exact commit must
   still be current main. No Mac job waits in this mode and nothing publishes.

3. Stage the three local files in a uniquely named private **draft prerelease**,
   explicitly as the owner. Do not publish this staging draft, modify its
   assets in place, or use the stable version tag. The helper does not upload
   anything. Example, substituting the actual package directory:

   ```sh
   pkg=/absolute/private/path/local-mac-package
   sha=$(git rev-parse HEAD)
   version=$(sed -n 's/^    version: "\(.*\)"$/\1/p' blood/package.blood)
   stage="local-mac-stage-$sha"
   gh release create "$stage" --repo wheregmis/threadlane --draft --prerelease \
     --target "$sha" --title "Owner-local Mac staging $sha" \
     "$pkg/Threadlane-$version-macos-arm64.zip" \
     "$pkg/Threadlane-Blood-$version-macos-arm64.zip" \
     "$pkg/local-mac-receipt.json"
   gh api --paginate repos/wheregmis/threadlane/releases --jq \
     ".[] | select(.tag_name == \"$stage\") | {id,tag_name,draft,prerelease}"
   # Use the exact numeric ID of that draft, not a guessed or latest release:
   gh api repos/wheregmis/threadlane/releases/RELEASE_ID/assets --jq \
     '.[] | {id,name,size,digest,uploader:.uploader.login}'
   ```

4. Dispatch **Owner local Mac release** on main with the exact source SHA,
   successful Linux run ID, numeric draft ID and all three numeric asset IDs
   and independently recorded local SHA-256 values. First use `publish=false`
   for a verification-only run. This checks repository, owner/triggering actor,
   first attempt, current main, draft and each asset's uploader/ID/hash/size,
   exact Linux workflow/run/jobs/artifacts, and fixed archive contents and
   embedded source identity and byte equality across both mirrors without executing or unpacking archive files onto
   the runner. The fixed Mac member list allows only canonical AppleDouble
   sidecars for existing members, containing a sole provenance xattr and no
   resource fork or additional metadata. Their raw bytes must match across
   mirrors. The local Mac checks the restored xattr payloads and native code
   signatures without stripping metadata. macOS may assign its own consistent
   provenance to otherwise unannotated extracted members; this is not archive
   evidence and no other unexpected attributes are allowed. Apple signature validation is owner-local, not a hosted Linux
   signature attestation. GitHub requires Contents write to read private
   draft releases; an isolated owner-only, exact-main retrieval job has that
   permission solely for fixed GET operations. It never parses the archives
   or local receipt, never writes release state, and has no signing secrets.
   It hands only the three owner-digest-bound files and exact
   draft/author/uploader/asset evidence to the separate read-only verification
   job via an immutable, short-lived same-run Actions artifact. This
   repository is public: signed-in repository readers may download both the
   `retrieved-owner-mac` and `verified-local-release` artifacts before
   publication (one-day retention). They contain only the intended public
   binary candidates and bounded evidence, not signing keys, credentials or
   private paths. They are not signed stable releases. The draft itself stays
   unpublished and restricted. The verifier rechecks the evidence hash,
   source, IDs and every explicit owner digest before parsing. No signing key
   is available to either job. Missing data, stale
   main or any discrepancy refuses; never make the draft public or change
   repository-wide permissions to make verification pass.

   If verification succeeds and the same SHA is still current main, dispatch
   a new first-attempt run with **publish=true** and the same exact inputs.
   The workflow re-verifies everything, hands the hash-bound package to the
   separate signer job, rechecks bytes and current main, and uses the existing
   freshness/anti-clobber publication mechanism. Do not run it concurrently
   with a normal publishing dispatch. The release tag always identifies the
   exact tested main commit, never the prior commit whose hosted Mac failed.

The draft is retained for inspection; delete it manually only after the stable
release and Blood mirror are verified. A failed verification or publishing run
does not authorize changing source tags, bypassing tests, moving signing keys,
or replacing existing releases. The restricted staging draft, temporary Actions artifacts and owner-local
receipt establish provenance and exact bytes, not independent security
attestation of the owner's Mac. This workflow has no install or device-update
side effects.
