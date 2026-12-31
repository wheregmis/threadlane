<h1 align="center">
  <img src=".github/threadlane.png" width="420" alt="Threadlane">
</h1>

<p align="center">
  <b>Your coding agents. Your machines. You approve what ships.</b><br>
  Run Codex, Claude Code, OpenCode and Antigravity as a team, on the Macs and Linux boxes you already own.
</p>

Threadlane is a desktop app and a terminal command, written in [Blood](https://github.com/anomalyco/blood). You talk to a project's agents in plain words. They propose tasks, and each task runs in its own Git worktree with the agent CLIs and logins you already have. New projects start in **Auto**. Agents can start eligible goal plans and review changes and GitHub updates. GitHub writes ask by default. The owner can explicitly allow supported actions for one project and attached repository; those scoped grants are checked again before execution. Other permitted writes still ask in Inbox; unsupported actions remain blocked. See [what needs approval](blood/README.md#decide-what-needs-your-approval).

Set the default and maximum for your space under **Settings → Agent autonomy**. Open **Approvals** in a project to change its mode or turn individual features off. Auto uses your agent quota and can send project data to the configured providers.

## Install

For Macs with Apple silicon and macOS 15 or later, and for Linux with glibc 2.38 or later on x86_64 or arm64:

```sh
curl -fsSL https://raw.githubusercontent.com/wheregmis/threadlane/main/blood/install.sh | sh
```

This installs **Threadlane** and the `threadlane` command. Update it later in **Settings**, or with `threadlane update`. You also need at least one agent CLI (`codex`, `claude`, `opencode2` or `agy`), installed and signed in.

[The guide](blood/README.md) covers [what Linux needs](blood/README.md#install-update-and-notifications), [running tasks](blood/README.md#run-and-resume-a-task), [approvals](blood/README.md#decide-what-needs-your-approval) and [other machines over SSH](blood/README.md#run-over-ssh).

For outbound remote workers without cross-network SSH access, see the [Cloudflare relay transport](relay-client/README.md) (CLI enrollment, self-hostable development milestone).

## Develop

Install [Blood 0.0.28](https://github.com/anomalyco/blood/releases/tag/v0.0.28), then run these from this folder:

```sh
make run     # build and start the app
make check   # type check and lint
make test
```

`make` uses `scripts/blood_cache.py` to keep Blood's compiler cache outside checkouts with a
four GiB budget and official prune after each validation command. [Validation caches and
temporary files](blood/README.md#validation-caches-and-temporary-files) explains cleanup and
evidence preservation. `scripts/bundle-blood.sh` builds the Mac app. [How to publish a release](blood/README.md#install-update-and-notifications).

## The Rust version

Threadlane was first written in Rust. That retired implementation has been removed from the current tree and is preserved in [Git history](https://github.com/wheregmis/threadlane/tree/5b51d24e657ef3ab134c2a2e0b3e9015af63148d/old). Its last release is [v0.1.84](https://github.com/wheregmis/threadlane/releases/tag/v0.1.84).

## License

[MIT](LICENSE)
