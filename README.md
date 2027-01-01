<h1 align="center">
  <img src=".github/threadlane.png" width="420" alt="Threadlane">
</h1>

<p align="center">
  <b>A software factory on your own machines.</b><br>
  Give your team a goal. Follow the work. Decide what ships.
</p>

<p align="center">
  <a href="#install">Install</a> · <a href="blood/README.md">User guide</a> · <a href="#develop">Develop</a> · <a href="https://github.com/wheregmis/threadlane/releases">Releases</a>
</p>

Threadlane is a native desktop app and CLI for running Codex, Claude Code, OpenCode and Antigravity as a team on the Macs and Linux machines you already own. It is built in [Blood](https://github.com/anomalyco/blood). The hub keeps the board locally; agents use their existing CLIs, model settings and credentials on the machine that runs each task.

![Threadlane task board with queued, running, in review, and finished work](.github/screenshots/readme-tasks.png)

## From goal to pull request

- **Give work to your lead.** Describe a goal in plain words. The lead can break it into tasks, route them to team members, and report back. Follow the conversation and task progress in one place.
- **Run work in parallel.** Assign roles, agents, models and machines. Each task uses its own Git worktree and branch. Dependencies hold downstream tasks until their prerequisites are ready; workers use configured capacity and fallback settings.
- **Repeat what works.** Create visual software workflows and scheduled routines for recurring work. Keep project notes and skills available to the team.
- **Review before shipping.** Inspect the actual changes, review findings and pull request status. Inbox brings questions and actions that require a decision to you.
- **Work across machines.** Use local workers or SSH, or enroll a remote worker through the optional self-hosted encrypted relay. An iPhone companion can connect to the Mac hub; see the [phone setup](blood/README.md#use-threadlane-on-an-iphone).

### Project conversation

![Threadlane project chat, with a plan handed off to the team](.github/screenshots/readme-chat.png)

### Software workflows

![Threadlane workflow showing build, verification, and review stages](.github/screenshots/readme-workflow.png)

### Code review

![Threadlane review surface showing a changed file and diff](.github/screenshots/readme-review.png)

*All screenshots are rendered by the actual Threadlane UI from fictional gallery fixtures; they do not show a live workspace.*

## You stay in control

New projects start in **Auto**. Agents may start eligible goal plans and review work without asking each time. GitHub writes ask by default, unless the owner explicitly allows a supported action for that project and attached repository. Scoped grants are checked again at execution; unsupported actions remain blocked.

Set the default and maximum autonomy in **Settings → Agent autonomy**, or change a particular project in **Approvals**. You can inspect decisions in Inbox and pause work. Auto consumes your agent quota and may send relevant project data to the configured providers. The relay routes encrypted messages, not agent execution. Read the [approval rules](blood/README.md#decide-what-needs-your-approval) and [worker setup](blood/README.md#run-over-ssh) before connecting a machine.

## Install

For Apple silicon Macs with macOS 15 or later, and Linux with glibc 2.38 or later on x86_64 or arm64:

Install `minisign` first (`brew install minisign` on macOS, or `sudo apt install minisign` on Ubuntu/Debian). The standalone installer verifies the release signature before installing.

```sh
curl -fsSL https://raw.githubusercontent.com/wheregmis/threadlane/main/blood/install.sh | sh
```

This installs **Threadlane** and the `threadlane` command. Install and sign in to at least one agent CLI (`codex`, `claude`, `opencode2` or `agy`) on each machine where it will run. GitHub writes use an authenticated `gh` CLI on the relevant machine.

1. Open Threadlane and attach a local Git repository as a project.
2. Configure your team and worker machines.
3. Create a task or give the lead a goal in Chat.

Update later in Settings or with `threadlane update`. Keep the hub and its workers on matching versions; the iPhone app is built and installed separately. See [install, updates and Linux requirements](blood/README.md#install-update-and-notifications), [agent setup](blood/README.md#set-up-the-agent-clis) and the [relay client](relay-client/README.md) for outbound connectivity without cross-network SSH. The relay is self-hostable, not a requirement for local operation.

## Develop

Install [Blood 0.0.28](https://github.com/anomalyco/blood/releases/tag/v0.0.28) and the platform dependencies in the [development guide](blood/README.md), then from the repository root:

```sh
make run     # build and start the app
make check   # type check and lint
make test    # tests
```

The Makefile uses `scripts/blood_cache.py` to keep the compiler cache outside checkouts with a four GiB budget and official pruning. See [validation caches and temporary files](blood/README.md#validation-caches-and-temporary-files). `scripts/bundle-blood.sh` packages the Mac app. See [CI and releases](blood/README.md#ci-and-releases) before publishing.

### Repository

The Blood workspace keeps the app and its local libraries in one pinned build, with a shared dependency lock. The app stays in `blood/`; new reusable packages live under `pkg/`. `make check` and `make test` cover all workspace members.

| Path | Purpose |
|---|---|
| [`workspace.blood`](workspace.blood) | Workspace members and Blood compiler pin |
| [`package.lock`](package.lock) | Shared lock for fetched Blood dependencies |
| [`pkg/identity/`](pkg/identity/) | Pure legacy identity hash, without host capabilities or FFI |
| [`pkg/diff/`](pkg/diff/) | Pure unified diff parser and quote formatter |
| [`pkg/check-report/`](pkg/check-report/) | Pure workflow job results and report formatter |
| [`blood/`](blood/) | Native UI, CLI, local hub, task scheduling, approvals, workers, persisted board and tests |
| [`ios/`](ios/) | iPhone companion and device/relay integration |
| [`relay/`](relay/) | Optional Cloudflare Worker and Durable Object transport |
| [`relay-client/`](relay-client/) | Device enrollment and encrypted relay client |
| [`scripts/`](scripts/) | Build, packaging and bounded validation tooling |
| [`website/`](website/) | Static public website |

The README images are generated by the `gallery renders README screenshots` test in [`blood/gallery.blood`](blood/gallery.blood), with `THREADLANE_GALLERY` pointing to an owned output directory. Run only that test (`python3 -B scripts/blood_cache.py run --scratch-db -- blood test blood/gallery.blood -k "gallery renders README screenshots" --exact` from the workspace root). It uses the headless native renderer and requires no test board or provider credentials.

## The Rust version

Threadlane was first written in Rust. That retired implementation has been removed from the current tree and is preserved in [Git history](https://github.com/wheregmis/threadlane/tree/5b51d24e657ef3ab134c2a2e0b3e9015af63148d/old). Its last release is [v0.1.84](https://github.com/wheregmis/threadlane/releases/tag/v0.1.84).

## License

[MIT](LICENSE)
