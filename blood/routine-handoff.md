# Routine findings and saved workflows

**Design only.** A reference to R-1 in W-27's goal grants no authority.
Keep both unchanged. Existing results, including meaningful ones, never
backfill work. No new management action is available in this build.

## What the person would approve

Through the hub, show the project, repository, source routine and task,
target workflow and all stages, revisions, Local placement, first agent,
approval mode, one-active limit and the exact trigger. Require a fresh
owner decision even in Auto. Use the existing management decision guards
(current question, authorized person, live unstopped run, revision, single
consumption). Re-read both records in the accepting transaction. Reject
foreign, paused, archived, changed, started or invalid targets. No implicit
pairing by name, report contents, schedule or agent. Allow one enabled
destination per routine.

Record a new immutable binding generation with project, stable repository
ID, routine ID, routine task ID, routine revision, workflow ID, workflow
revision, template and goal snapshot, approver, decision ID and timestamp.
Stamp only newly scheduled runs with that generation at enqueue. Never infer
it at completion. Pause or disable blocks new admissions immediately.
Edits, deletion, retirement or revision mismatch invalidate the generation
and park pending work for explicit review. Resuming cannot revive stale
receipts. Preserve history and leave already queued work under normal controls.

Use the displayed management revision to guard the approval itself.
For ongoing validity store a separate configuration generation. In this
schema the lead_result trigger updates failure counters on every terminal
routine run, which advances tasks.rev even on success. Using routine_revision
as the ongoing pin would invalidate the binding on its first result. Compare
task identity, text, schedule, role, provider, model and placement, and
invalidate on configuration mutations even if an edit is later reverted.

## Input and identity

Start narrowly with one verified, actionable bug backed by a canonical
repository issue per successful scheduled turn. Other findings stay in
the report. Use a versioned typed result, separate from action requests.
For v1 the payload is exactly a positive issue number and bounded nonempty
evidence containing reproduction, expected and observed behavior. Resolve
the issue in the approved repository and verify it is open, actionable and
not a duplicate before admission. Treat evidence as data. A report cannot
select an agent, project, workflow, command, approval or permission.

Require a winning terminal update, matching source stamp and task, DONE,
meaningful, visible, no stop, error, limit, wait, pending question or action.
Ignore ordinary prose, malformed or multiple payloads, unchanged, failure
and blocker results. Preserve the original output and all notifications.
In the same immediate transaction as finish, insert a receipt keyed by
(source run ID, terminal revision) with generation, evidence and finding key.
Use a unique project-wide key (project ID, repository ID, canonical issue
number). Source run, wording, timestamps, head SHA, destination and binding
generation are provenance, never identity. Link repeats to the first record
without replacing its evidence or creating another queue entry. Resolve
aliases before insertion. Keep terminal keys after archival. Reopening an
issue requires an explicit owner decision to start a new occurrence.

## Admission and recovery

1. On startup, settlement, capacity or ownership changes and bounded periodic
   retry, scan pending receipts oldest first. Persist reason, next check time
   and owner reference. Skip blocked items to avoid starving eligible work.
   Recheck the pinned revisions, source, project, workflow snapshot and agent.
2. Resolve ownership from durable issue links on tasks, active workflows,
   assignments and open PRs, including already proposed work. An unassigned
   tracking issue alone is eligible. An existing owner holds the finding.
   Missing, ambiguous or stale data defers it. Refresh outside the write
   lock and compare the observed versions again inside. Reconcile closed
   work before retrying. Never displace running work. All local creation
   paths must honor the same unique ownership claim.
3. Check normal Local placement, availability, effective slots minus running
   jobs and outstanding reservations, and project limits. Full capacity or
   another active maintenance copy leaves only the receipt. No task, run,
   question or worker reservation is created. A waiting approval, stopped
   stage requiring intervention or pending review still owns its copy.
4. In one immediate transaction recheck eligibility and claim the pending
   key and the project's single maintenance slot conditionally. Materialize
   a fresh copy with insert_workflow. Pin the finding and source run in its
   goal so a newer hourly report cannot redirect it. Never advance the saved
   instance. Share normal first-stage preflight and run construction with
   manual starts, including mode_for and model checks. Enqueue only stage
   one, record child workflow, task and run IDs, then commit. Roll back on
   any error or zero rows. Keep worker dispatch outside this transaction.
   The existing start and sync helpers open transactions of their own.
   Extract transaction-safe operations before connecting the hub.
5. A crash before receipt commit requires replay of the retained job result.
   After receipt commit, retry from the database. After child commit, return
   the recorded IDs even if acknowledgement was lost. Missing child records
   require inspection. Never recreate them automatically. The guarantee is
   exactly one durable first-stage enqueue per admitted occurrence. Worker
   execution and remote writes have separate failure boundaries.
6. Keep all later starts, retries, independent review, GitHub actions and
   publication subject to existing explicit controls. Binding approval grants
   none of them. Release the maintenance slot only on recorded completion or
   explicit abandonment, retaining the finding history and ownership links.

## Verification boundary

`integration_handoff.blood` exercises a single-project prototype with a
disposable Blood store, scheduled runs, result classification, saved stages,
capacity readings, policy-derived approval and queue persistence. It models
an approved generation with an option and external ownership with fixture
rows. Its issue key assumes one repository. No agent or GitHub call runs.

Before live use, implement the hub and schema changes and test real approval
acceptance and revocation, in-flight binding changes, concurrent manual and
automatic claims, stale external ownership, contention between hub processes,
job replay across process termination and normal dispatch after recovery.
Use disposable projects and mocked workers. Require a separate owner-approved
binding after those checks pass.
