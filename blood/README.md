# Threadlane in Blood

Install [Blood](https://github.com/anomalyco/blood) 0.0.25. From this folder on Apple Silicon with Xcode Command Line Tools installed, run

```sh
export PATH="$HOME/.blood/bin:$PATH"
export BLOOD_CC=/usr/bin/clang
blood pkg fetch
blood run
```

## Run and resume a task

Sign in to the agent CLI on each machine where it will run. The Blood app
uses the CLI's PATH and credentials on that machine. From the repository
root, `make run` targets the checkout. Override it with
`THREADLANE_WORKSPACE=/absolute/path/to/repo make run`. Launching the binary
directly uses its working directory by default.

1. Choose **New task**, enter a prompt, select **Create** and open the card.
2. Select Codex, Claude, OpenCode or Antigravity and a machine. Choose **Run task**.
3. Open **Inbox**. Check the machine, workspace and prompt, then approve once
   or decline. A worker waits up to 7½ minutes. A missing answer expires closed.
4. Reopen the task for the result. Enter a follow-up and choose **Resume session**
   on a specific history entry. Starting a new task run creates a fresh session.

Threadlane saves the provider's native session ID and routes follow-ups to
the original CLI and machine. Keep the same login, checkout and worker name.
The CLI must still retain that session. The worker flags a changed session ID
in history. Older runs without a session ID can only start fresh.

All desktop agents wait for launch approval, including resumed turns. Claude's
PreToolUse hook also pauses individual tool calls for the Inbox. Its built-in
tools are limited to Read, Grep and Glob. Codex requests a read-only sandbox.
OpenCode and Antigravity use their own permission settings and can edit files.
After launch these three CLIs handle their own tool permissions. A CLI requiring
a terminal can fail in this noninteractive worker.

## Run on other machines

Build the native app on each machine with `make build`. Mount the same private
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
Each target has one slot per desktop. A shared ticket can be claimed once.
A queued task stays with its target when a worker goes offline. A crashed
worker's claimed job is never automatically replayed.

Each worker uses its own checkout. File changes stay on that machine.
This transport requires a shared filesystem and does not use Rust's network relay.

## Terminal runs

From the root after `make build`, run

```sh
./blood/threadlane --run-task Codex "Summarize the tests"
```

Use `Codex` (codex), `Claude` (claude), `OpenCode` (opencode) or
`Antigravity` (agy). The terminal command itself authorizes a fresh local
run. It runs independently of desktop approvals and history.

## Persistence and recovery

Use one desktop window per snapshot. Threadlane saves project data, prompts,
sessions and output in plain text in `~/.threadlane-blood.json`. An unreadable
or invalid snapshot stops startup with exit code 2. The process timeout is
ten minutes and capture is limited to 64 KiB. Closing the window leaves
workers running. Reopen it with the same shared mount and click the reconnect
button or navigate to Inbox to refresh saved jobs. Recovery requires their
job directories to still exist. Results are cleaned up after saving.

Run `make test`, `make check` and `make build` from the repository root.
