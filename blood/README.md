# Threadlane in Blood

Install [Blood](https://github.com/anomalyco/blood) 0.0.25. From this folder on Apple Silicon with Xcode Command Line Tools installed, run

```sh
export PATH="$HOME/.blood/bin:$PATH"
export BLOOD_CC=/usr/bin/clang
blood pkg fetch
blood run
```

## Run a local task

Install and sign in to the CLI you want to use. Start the app from a terminal
where that CLI is on PATH. From the repository root, `make run` uses the
checkout as the workspace. To target another checkout, run
`THREADLANE_WORKSPACE=/absolute/path/to/repo make run`. A direct binary
launch defaults to the current directory. All project boards share this directory.

Choose **New task**, enter the prompt, click **Create**, open the new card,
choose an agent and click **Run task**. Opening or creating a card never
starts a process. The sample cards, chat and Inbox are still local examples.
A run sends the task text to the selected CLI using its existing login.
Codex requests read-only access and Claude limits built-in tools to Read,
Grep and Glob. OpenCode and Antigravity use their configured permissions
and can change files. Each run starts a fresh turn.

For the same dispatcher from a terminal after `make build`, run from the repo root

```sh
./blood/threadlane --run-task Codex "Summarize the test suite"
```

Agent names are `Codex` (codex), `Claude` (claude), `OpenCode` (opencode)
and `Antigravity` (agy). The terminal prints the status and response and
exits with 0 on success, 1 on task failure or 2 for invalid input or I/O errors.

## Local hub

One agent can run at a time per window. A Blood worker runs the CLI with
a ten-minute timeout and a 64 KiB capture limit. Open the task for results,
newest first. Closing the app disconnects the worker. It can keep running
until the timeout and leave a result in the system temporary directory.
The app has no remote scheduling, session resume or live approval routing yet.

Desktop tasks, chat, decisions and run history are stored in plain text
in `~/.threadlane-blood.json`. Unsaved drafts may be included. Terminal runs
do not update the desktop snapshot.
An unreadable or invalid file stops startup with exit code 2. Move the file
aside to start fresh. Use one window at a time because writes replace the snapshot.
Approvals only change the displayed status. Management pages show sample rows.

Run `blood test` for headless rendering and state checks. Run `blood check`,
`blood lint` and `blood build -o threadlane` to verify the package and native link.
