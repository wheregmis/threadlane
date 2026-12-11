# OpenCode: no no-progress compaction guard yet (#913)

**Decision:** Threadlane does not stop OpenCode runs for repeated compaction
without progress. Its transport has no reliable compaction signal, so a
guard would have to guess from timestamps or token counts, which #913 rules
out. The wall-time limit stays the only bound on such a run.

## What Threadlane's transport carries

Threadlane drives OpenCode 2 with
`opencode run --standalone --format json --auto --agent threadlane-runner`
(`crates/threadlane-backend-opencode/src/lib.rs`). `--standalone` starts a
private server inside that one process, and Threadlane reads only its stdout:
one JSON object per line. It never connects to that server's event bus.

The rows `run --format json` writes, as documented and as the backend's fake
CLI reproduces (`crates/threadlane-backend-opencode/tests/fake.rs`):

| `type` | What Threadlane does with it |
| --- | --- |
| `step_start` | ignored |
| `text` | the assistant's text, and the run's final text |
| `tool_use` | a finished tool call and its result |
| `step_finish` | adds the step's `tokens.input`, `tokens.output` and `cost` to the run's usage |
| `error` | ends the run, as a usage limit where the error says so |

None of them says that the session was compacted. OpenCode reports compaction
on its server's event bus (`session.compaction.*` events, per OpenCode's
compaction documentation), and in the stored session as a compaction message
part. Neither reaches the `run --format json` stream that Threadlane reads.

## Why counts and timestamps are not enough

`step_finish` token counts drop after a compaction, but they also change for
ordinary reasons: a step with little new input, a cache hit, a provider that
reports differently. A run of steps with similar input counts can be a loop
or steady work. Nothing in the stream says whether a step advanced the task
(the issue's "progress signal"). A changed file, a tool call or a progress
note would each need a definition that holds for every task. So the stream
offers neither of the two signals the guard needs.

## What would change this

Revisit the guard if one of these holds, and verify it with a sanitized trace
of a real compaction loop first:

- `opencode run --format json` starts writing a compaction row (for example a
  `step_finish` with a compaction reason, or its own row type), or
- Threadlane switches to driving OpenCode through its server API and can
  subscribe to `session.compaction.*` there.

Until then, a run caught in such a loop ends at its wall-time limit, like any
other stalled run: it fails with "the run hit its wall-time limit", which
counts as an attempt. The task's worktree stays until the task ends, as for
any failed run.

## Sources

- OpenCode compaction documentation: https://opencode.ai/docs/compaction
- A reference for the `opencode run --format json` rows:
  https://takopi.pages.dev/reference/runners/opencode/stream-json-cheatsheet
- The OpenBot observation that prompted #913:
  https://github.com/nightly-labs/openbot/commit/e38cc45e9155ccbfc67ce3e1c78d9109c6a1159a
