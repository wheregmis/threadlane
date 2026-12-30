# Threadlane 0.2.4

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install).
The Rust app stays on v0.1.84. Blood is now pinned to v0.0.27.

- Routines distinguish completed, partial and blocked objectives. They retain paginated issue evidence, track prior results and approval references, and retry unfinished work. Issue label proposals are explicit, individually justified and approval-gated. Saved workflows show dependency order, actual queued/running states and whether a routine intake link is enabled; automatic intake still requires an explicit binding and verified repository/issue ownership.
- Tasks show recovery links and actual workflow dependencies. An owner can explicitly supersede failed work after reviewing a finished replacement, without losing historical runs or silently changing dependency edges. Dormant archived chat turns no longer remain in progress or relaunch after restart.
- On iPhone, touch scrolling uses precise drag phases and natural decaying momentum, drawing at most once per display-link tick. New touches, edges, cancellations and Reduce Motion stop or limit the coast. Normal board polling waits briefly during motion (at most 350 ms beyond its due time); pending actions remain urgent. The Simulator build and real linked Home event-path regression were verified; physical iPhone smoothness has not yet been verified.
- Home groups GitHub news by exact pull request, with expandable event history and current results. Read-only summaries do not settle actionable news. Approved screenshot uploads are filtered by exact receipt identity rather than suppressing an author's genuine feedback. Linked successor, transient status, exact displayed dismissal and current head/owner checks preserve real actionable news, and repeated review clicks do not start duplicate live reviews of identical commits.
- Worker status separates current exact-build compatibility from historical update attempts. Concurrent Git worktree preparation is serialized per common repository and preserves dirty or unfinished checkouts. Explicitly mapped non-Git remote folders remain read-only by default.
- Changed work records the exact review skip reason where available and distinguishes queued, stale and verified review evidence. Guarded owner-approved retries for hosted workflow jobs that never acquired a runner pin run, job, attempt and current commit, recheck before requesting the retry and warn about dependent jobs. Paired reviewer evidence tooling preserves exact base/head environment failures as failures, not passes; it does not reconstruct the historical reviewer incident or waive required checks.
- Reviewed merge mode offers a bounded explicit owner-approved batch of independently reviewed eligible heads; automatic unattended merging stays fail-closed because GitHub's merge API cannot atomically pin base and review evidence. Revoked/expired or changed approvals cannot send a new merge. Existing action and publication approvals remain intact.
- Learned decision preferences are narrowly limited to explicitly remembered report-format answers and exact project, evidence, choices, provider, role, model and worker/policy scope. Practice evaluation uses cited independent cases; automatic execution requires separate explicit opt-in and at least five distinct exact-cited agreements with zero errors, rechecks current scope on the existing local task, and separately checks the new unapproved continuation before any worker start; it does not grant permission to approve work, publish, merge, access credentials, or change security settings.

**Upgrade together:** board schema 39, linked-board and worker protocols 41. Finish outstanding decisions before upgrading the desktop, linked clients, workers and iPhone relay/client together. Use matched builds for the new fields and actions; reconnect and refresh before approving or retrying work. Older incompatible versions fail closed. Restored boards retain historical evidence without replaying approvals or learned authority. If a coordinated upgrade is not available, stay on your previous matching builds.

### Change-aware pull request checks

The Blood workflow keeps the same Ubuntu check status for every PR. A narrow,
reviewed path allowlist is evaluated by the classifier from the PR's exact base
commit, against both the author's diff and the synthetic commit being tested.
Unknown files, new/deleted/renamed files, common code, dependencies, changes to
the check itself, consolidation branches/history, and ambiguous ancestry run
the full suite and fixtures. The first classifier PR also runs full.

- Existing documentation-only edits (and the already-separate static website)
  avoid installing the Blood toolchain. Website-only changes still run the
  actual static-site validation.
- Rendering-only changes in the explicit allowlist run full-project
  `blood check`/lint and the compiler's all-reaching tests for every changed
  Blood source. An unavailable, empty or unrecognized selection causes the
  complete test and integration lane to run. A failed selected test fails CI.
- Relay *test-only* edits run the compiler/lint, native executable build, Node
  tests and real relay fixture without unrelated package/install/SSH exercises.
  Relay runtime, authentication, lockfiles, configuration and shared changes
  still run full.
- Each integration branch or PR containing merge commits, merge queue event,
  and push to main runs the full Ubuntu suite. Add the `full-ci` label before
  opening/synchronizing a PR to request full validation on that event; ordinary
  label edits do not restart CI. To run it immediately, use the existing
  **Run workflow** validation-only dispatch (`publish=false`) on the PR branch
  and choose the required platform. Manual release dispatch still validates
  all three platforms and signs/publishes through the existing unchanged gate.
- Fast PR lanes intentionally do not produce development worker artifacts.
  A validation-only dispatch produces the exact-build artifact, or use the
  full aggregate/main validation. Restored native objects/dependencies still
  cannot substitute for test verdicts.

#### Timing baseline

Observed successful Ubuntu runs
[52695000050](https://github.com/wheregmis/threadlane/actions/runs/52695000050),
[52696128738](https://github.com/wheregmis/threadlane/actions/runs/52696128738)
and [52695198726](https://github.com/wheregmis/threadlane/actions/runs/52695198726)
took 6m12s, 7m26s and 7m16s respectively, excluding queue time. The native Blood
test step took 76–102 seconds. The measured package-and-integration tail alone
took 241–278 seconds; that tail is omitted by the rendering lane. These are
observed existing-run durations and proposed avoided work, not measured
post-change cloud runtime or a guaranteed PR duration.

On the pinned 0.0.27 compiler at the release baseline, the full test inventory
listed 483 tests; the five allowlisted targets selected 5–112 tests each and
an example two-file selection (faces and graph) listed 113 distinct tests.
A local macOS run of the five phone-scroll reaching tests executed all five
without verdict caching in 60.58 seconds (including native compilation).
Ubuntu fast-lane runtime remains to be measured on a real fast-scope PR after
this workflow lands.
