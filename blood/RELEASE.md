# Threadlane 0.2.5

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install). The Rust app stays on v0.1.84; Blood remains pinned to v0.0.27.

- Approvals now offer separate repository-scoped Ask/Allow controls for local comments, title-only edits and ordinary labels. All default to Ask; enabling a grant does not approve earlier pending decisions. Each permitted action is checked again before execution, is pinned to github.com, and can be revoked even after detaching the repository. Remote writes, commands, sensitive operations, and issue creation, PR opening or branch updates still require approval. (#1269, #1298)
- iPhone scrolling uses touch timestamps and decaying momentum, with refresh-rate-independent handling of fast direction reversals. Simulator/native fixtures cover the correction; physical-device feel has not yet been confirmed. (#1258, #1263)
- Home keeps actionable GitHub feedback visible after marking news read. Inbox fixes can wait behind a busy owning worker rather than requiring another click solely because capacity is full. Pull-request refresh honors repository selection and pinned reviewer placement. (#1260, #1283, #1297)
- Workflows route factual questions to Lead and retain workflow context. Routine issue-label validation preserves paginated inventory evidence across same-session correction and keeps label changes approval-gated. Nightly suggestions validate their evidence and retry outcomes. (#1259, #1266, #1268, #1289, #1294)
- Live Lead chat is distinguished from delegated tasks. Rust import previews explain standing rules and paired-machine recovery while scoped project memory preserves revision history. CodeRabbit review requests respect cooldowns. (#1284, #1285, #1287, #1291, #1293)
- Scoped PR validation skips unnecessary work on documentation and website changes, with conservative full-check fallback. Main, integration and release gates still run the full suite. Bounded verification checks supplement rather than replace required tests. (#1256, #1257, #1264, #1265)

**Upgrade together:** board schema 39, linked-board protocol 42, worker relay protocol 42. Use matching desktop and worker builds; finish outstanding decisions, reconnect and refresh before approving or retrying work. The linked iPhone app is built and installed separately. The disposable compatibility fixtures cover 41/42 requests and reconnect behavior, not every historical binary. Older incompatible builds must be updated through the supported workflow. If a coordinated upgrade is not available, stay with your existing matching builds.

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
