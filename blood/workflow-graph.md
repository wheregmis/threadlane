# Parallel inspection workflows (version 2)

The existing workflow editor can turn an ordered writer chain into a bounded
graph with **Add parallel inspections**. The last writer is the common input
for two read-only Codex observations. Save makes ordinary dependent task rows
and an immutable template snapshot, without running them. Start one eligible
task at a time from the workflow card; a second observation can be queued
while its sibling is running, subject to the existing station's capacity.

The graph is not arbitrary DAG execution. Version 2 currently permits a
single writer root and a single sequential writer spine, followed by at least
two observation leaves, all depending on the final writer. Each explicit
edge uses a zero-based stage index, must point to an earlier stage, and must
match the task's stored dependency. A cycle, missing predecessor, observer
used as a writer input, or work-producing fan-in is refused. Returning to
ordered mode drops the observation leaves from the unsaved draft only.

Each observation uses its own existing fresh-worktree execution path pinned
to the same current writer receipt. The worker's fixed native Codex
read-only CLI configuration is required; project MCP/config directories, custom write/env grants and non-Codex
observation actors are refused. These are model observations, not trusted
test execution or coverage, and the provider CLI policy is not independent OS-level process attestation. The controlled profile disables apps, hooks, plugins and MCP configuration; a provider refusing flags is blocked, never retried as a writer. Before any provider start, that station must pass a bounded credentialless
probe using the selected canonical Codex executable and a tiny disposable
fixture: a positive file read, a rejected write, and a local config/read
RPC reporting read-only, approval never, empty MCP and disabled side-effect
features (including browser/computer tools), no web search and no inherited
model-shell environment. The RPC runs without network or the real home (native Mac profile
or Linux PID/network namespace, standalone CLI). The actual provider turn
uses the same canonical native executable (not a task PATH wrapper) and control flags, rejects project config
or writable/environment grants, and fails closed on unsupported CLI/profile.
This is not proof of every possible provider-side effect or an adversarial
same-user executable replacement. The existing exact-worktree Git preparation
and receipt path still assumes a trusted project/station; this profile does
not sandbox its host-side Git hooks or filters. Do not scope this feature to
mutually untrusted repositories without a confined Git preparation path. A worker never checkpoints observer writes, and
dirty or changed observer heads cannot settle an exact stage receipt.
Successful siblings are retained when another sibling needs retry; changing
the parent invalidates every dependent receipt.

The fan-in is the separate independent review, not a merge. The hub verifies
every current typed completion and unchanged observation receipt against the
stored graph in the existing review queue transaction. A graph writer stores
its exact author/review checkpoint without requesting an early review. Do
not treat an earlier review as a post-join review. The original publisher
and owner approval gates remain. No automatic progression, routine intake,
repair loop, multi-writer integration, GitHub side effects, or cross-machine
unpublished handoff is enabled by this version.

Version 1 remains the ordered format. Its omitted graph fields preserve
existing serialized definitions. FAR version 47 is required for a board containing version 2 graphs; older
phones/desktops on the immediately preceding FAR46 profile receive their
original envelope for linear-only boards, but cannot send graph
draft wishes or receive a misleading linear view of a graph. Before deploying
version 2, verify matching worker/hub protocol and exact marker compatibility; a worker that lacks the
read-only field must not run a version 2 observer. YAML version 1 remains the ordered format and refuses graph fields. Version 2
YAML import/export preserves the exact graph fields (`after` zero-based indexes
and `observe: true`) through the same validated `WorkflowTemplate`. Import only
creates a visual draft; explicit creation copies the template into dependent
task rows without running any agent. Export writes the pinned definition only,
not goals, results, permission grants, machine paths or credentials. This is
not an arbitrary DAG/shell/conditional execution format. See the
[workflow YAML examples](README.md) for usage.
