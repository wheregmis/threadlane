# Threadlane 0.2.5

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install). The Rust app stays on v0.1.84; Blood remains pinned to v0.0.27.

- Approvals now offer separate repository-scoped Ask/Allow controls for local comments, title-only edits and ordinary labels. All default to Ask; enabling a grant does not approve earlier pending decisions. Each permitted action is checked again before execution, is pinned to github.com, and can be revoked even after detaching the repository. Remote writes, commands, sensitive operations, and issue creation, PR opening or branch updates still require approval. (#1269, #1298)
- iPhone scrolling uses touch timestamps and decaying momentum, with refresh-rate-independent handling of fast direction reversals. Simulator/native fixtures cover the correction; physical-device feel has not yet been confirmed. (#1258, #1263)
- Home keeps actionable GitHub feedback visible after marking news read. Inbox fixes can wait behind a busy owning worker rather than requiring another click solely because capacity is full. Pull-request refresh honors repository selection and pinned reviewer placement. (#1260, #1283, #1297)
- Workflows route factual questions to Lead and retain workflow context. Routine issue-label validation preserves paginated inventory evidence across same-session correction and keeps label changes approval-gated. Nightly suggestions validate their evidence and retry outcomes. (#1259, #1266, #1268, #1289, #1294)
- Live Lead chat is distinguished from delegated tasks. Rust import previews explain standing rules and paired-machine recovery while scoped project memory preserves revision history. CodeRabbit review requests respect cooldowns. (#1284, #1285, #1287, #1291, #1293)
- Scoped PR validation skips unnecessary work on documentation and website changes, with conservative full-check fallback. Main, integration and release gates still run the full suite. Bounded verification checks supplement rather than replace required tests. (#1256, #1257, #1264, #1265)

**Upgrade together:** board schema 39, linked-board protocol 42, worker relay protocol 42. Use matching desktop and worker builds; finish outstanding decisions, reconnect and refresh before approving or retrying work. The linked iPhone app is built and installed separately. The disposable compatibility fixtures cover 41/42 requests and reconnect behavior, not every historical binary. Older incompatible builds must be updated through the supported workflow. If a coordinated upgrade is not available, stay with your existing matching builds.

### Validation before release

Follow the [local checks and independent review process](README.md#ci-and-releases)
for ordinary PRs. Use `scripts/ci_scope.py` to plan additional local checks.
Daily validation on main cannot publish. For a development worker artifact between
runs, dispatch validation with `publish=false` on the matching ref and verify the
run SHA and platform. Only manual dispatch on main with `publish=true` can publish
after all three platform checks pass.
