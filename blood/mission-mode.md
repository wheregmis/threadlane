# Mission Mode (0.3 foundation and acceptance roadmap)

A mission is an owner-stated outcome, project scope, stopping condition,
time window for new dispatches and a finite number of distinct run IDs.
It is not a model budget in dollars or a new permission mode. An existing
run's retry can spend additional model time. The first slice is one mission
per project, adopted from existing task/Lead/workflow IDs. No agent-created
mission, no automatic start or fresh grant, and no claim that a model's
text proves completion. Owners can pause/resume or explicitly stop as goal
met/cancelled. Previously claimed work is not interrupted by a pause.
Independent approval and publication continue to use their existing gates.

The board lists actual task state and distinct claimed IDs consumed from
the limit. The Lead receives mission context when its chat/task is adopted.
Its same-project children and ordinary exact review children use the same
new-dispatch limit; cross-project Lead children cannot claim under it. A
mission is not a general project-wide resource cap: unrelated tasks retain
their current settings. Import/recovery does not recreate executable
mission settings. Existing workflow and task result receipts remain the
source of truth.

## Live details and evidence records

The mission card can expand to the latest real run/worker, saved checklist
count, pending decision, wait reason and dependency IDs for a bounded
subset of its tasks. Open task links lead to existing activity and controls;
the dashboard does not invent current tool activity. An owner can record a
terminal run's current exact workflow receipt or immutable author review
source. New runs and stale source records do not satisfy that checkpoint.
A correction note is pinned to the earlier terminal run and does not enqueue
anything; resolution requires the separately recorded newer exact source.
Ordinary retry, correction and review still use their own controls and
approvals. This is not independent proof that a checkout remains unchanged
on disk; candidate integration must recheck it before use.

## Read-only dependency and touch-set preview

Owners may save literal path declarations before or after a task (never
while its run is live). These are planning constraints, not sandbox grants.
The internal preview selects up to eight recorded same-repository Local writer
checkpoints with a common review base, rechecks existing owned checkout
proof and exact heads, and reads the changed paths from Git objects. An
ordinary author's scope conservatively covers the full review-base diff;
an exact workflow writer uses its receipt's start. Every actual path must
match the declaration, and overlapping declarations need a durable
dependency. A selected dependency must already be an ancestor of the
dependent head. Missing, no-op or unselected dependencies, remote sources,
unresolved corrections, changed/dirty worktrees and differing review bases
are refused. The initial strict station profile also refuses historical current-checkout worktrees without a recorded baseline and writers whose inherited baseline differs from their initial ownership marker; no metadata is inferred or rewritten. The preview has no candidate branch, no test or merge receipt,
and no new approval. Revalidate source, path admission and existing owner
authorization before any later integration. The owner Mac can request this operation from the native Mission details. Linked, phone and unsupported hosts cannot launch it.

## Isolated candidate foundation (local macOS only, not enabled)

The internal candidate foundation is exercised by disposable-repository tests only. No owner UI action launches it while the confined background worker is incomplete. A valid read-only preview is required to create one retained candidate. The hub records the train intent before initializing its
unique repository outside the authored repository. Source storage, selected
expanded trees and destination size are bounded (conservative 512 MiB total
estimate and 2 GiB free disk reserve). A fresh candidate imports only ordinary
Git objects through descriptor-relative nofollow reads and bounded exclusive writes, not refs, configuration,
hooks or external transport. The fixed local Git process is confined to
read-only source and writable isolated candidate paths, with network and
other executables denied. Selected object hashes/connectivity are verified
before creating the candidate-only branch. Each merge names an exact
source commit and records its attempted previous head before invocation,
then the actual new head or durable conflict/failure. Conflicts and partial
candidate files are kept; the original branches are never reset, merged,
deleted or pushed. Restart does not repeat a clone/init or pending action.
The initial implementation intentionally refuses non-macOS or unsupported
storage/profile, and retains at most one candidate per mission.

A successful candidate has a distinct typed candidate-source receipt and
is **unverified**. It is not a workflow receipt, a test execution result,
a reviewer verdict or a protected merge authorization. Trusted checker
support for this new source type remains a separate required slice. The local station remains trusted; this does not claim complete defense against a hostile account concurrently replacing live repository metadata used by the existing strict reader.

## Required production activation gate

The generic desktop/linked/phone action layer must not acquire the native
Libc capability merely to run a long Git operation. Before exposing either
button, route a one-shot owner-only request through the existing dedicated
background process pattern. Persist a typed intent in the owner's board
with exact mission revision, project, selected task/run/checkpoint IDs,
operation (preview or candidate), and nonce; generic options, imports,
restores, agent output and linked clients cannot create such an intent.
The preview-only worker now stores this optional typed intent in the existing mission record, avoiding a new option prefix or scheduler. A separate owner-native gesture and dedicated read-only CLI worker are enabled on Mac; candidate launch remains held. Pending intents expire for claim after two minutes; the read-only running lifetime is bounded to 40 minutes, with no automatic replay. An explicit new owner preview may replace an expired pending/read-only request; the previous nonce cannot publish a result. The owner account and private board are trusted; the nonce binds a durable request, not a boundary against malicious same-UID processes. Atomically claim that exact request once; a stale/restarted claim remains interrupted, never replayed. Re-read membership/source before operations
and store only the exact bounded result with the matching request/revision.
The worker alone gets Libc and strict native source reads. The detached process receives only an explicit board home and fixed system PATH, not the parent provider/credential environment. Recorded preview status rechecks the current task pins, dependency/ancestry evidence and expiry; changed sources show stale rather than a reusable current preview. UI tracks actual
pending/complete/blocked/interrupted state asynchronously, not speculative
progress. Candidate execution still needs a distinct owner click on that
exact completed preview; no worker may infer publication, check or merge
permission. Read-only preview activation requires restart, forged request, linked/phone denial, stale revision, responsive UI and native confinement evidence. Candidate execution still has its own required validation gate.

## Planned after foundation validation

Inspired by the community OpenCode Mission Control plugin (not an official
OpenCode feature), deliver these as separate verifiable slices:

1. Live mission dashboard: extend the first live status view to show exact dependency edges,
   current tool/activity, approval wait, reviewer, branch and pinned
   evidence. Derive status from existing durable run/step records; keep
   bounded pages and expose errors/stale worker state rather than guessing.
   Owner can attach new tasks explicitly and revise scope without changing
   prior grants. History separates revisions and terminal outcomes.
2. Checkpoints and correction/retry: retain run/receipt identity, exact
   commit and test observations; expose existing review correction and
   bounded fresh retry pathways. Never reset or delete a user's work.
   Changed heads invalidate stale proof and dependent integration plans.
3. File touch-set ownership: owner-visible declared paths, normal path
   validation and overlap detection, scaffolding/sequencing for shared
   paths. A declaration is a scheduling hint unless enforced and verified
   by the existing worker sandbox. Compare the actual changed tree against
   claimed scope; insist on approval for exceptions.
4. Complete candidate verification train: owner explicitly chooses current exact
   receipts; deterministic dependency order and disposable candidate branch.
   Verify the candidate after each successful integration using existing
   trusted checks; stop on conflicts, stale commits or failed tests with
   evidence. Do not alter source branches, reset agents, publish or merge
   without the existing exact owner authorization. Candidate success is
   not permission to publish.

Each slice needs native tests for race/stale evidence, failed/restarted work,
capacity/approval waits and prohibited side effects before it can be called
implemented.
