# Threadlane 0.2.7

For Apple silicon Macs and Linux. This release includes the unpublished 0.2.6 candidate. [Installation instructions](https://github.com/wheregmis/threadlane#install). Blood remains pinned to v0.0.28. The retired Rust app stays on v0.1.84.

- Reworked the repository as a pinned Blood workspace with reusable packages, native screenshots and improved README. Retired Rust source remains available in Git history. (#1360, #1362, #1363, #1365)
- Review stages and workflow handoffs now bind the exact author commit, worker and predecessor receipts; stale or partial evidence cannot silently satisfy downstream review. (#1359, #1367, #1368)
- The desktop can explicitly request check, lint and test observations from a trusted enrolled Linux verification station, with exact source snapshots, a pinned SSH identity, isolated workspaces, durable cancellation/reconnect handling and bounded retry evidence. Results are observations, not automatic approval or permission to merge. Station provisioning and owner opt-in are required; see [the station setup guide](host-git-reader.md). (#1369)
- Rejected ordinary or linear workflow tasks return to their original exact author checkout, then receive a fresh independent review; repeated unchanged rejection is bounded, and existing publication approvals remain required. Owner-enabled automatic progression of eligible linear workflows uses exact stage receipts and existing approval/admission gates. (#1371)
- Import and export versioned YAML v1 workflow templates through the CLI or visual editor. Templates do not grant permissions, start runs implicitly, or support unimplemented graph execution. (#1371)
- Copied/recovered boards retire original verification, correction and automatic progression authority. Unresolved verification jobs block export and deletion; protected internal execution evidence cannot be changed through generic options. Fixed release lint and isolated a synthetic Git LFS hook fixture. (#1371)
- Includes the earlier operational, approval, task handoff and cache lifecycle fixes merged since 0.2.5. The remaining workflow roadmap is tracked in [#1364](https://github.com/wheregmis/threadlane/issues/1364).

**Upgrade together:** board schema 44, linked-board protocol 46, worker relay protocol 51. Back up your board and finish or safely checkpoint active work before updating. Older desktop/schema and worker builds are not supported for the verifier. The linked iPhone client must be built and signed separately from the exact release tag for the paired device. An existing group-writable or otherwise untrusted verifier toolchain is refused; do not weaken its checks or enable verification automatically. The isolated tests do not establish live enrollment or trusted test-report provenance against an unrestricted same-account agent.

### Validation before release

Follow [CI and releases](README.md#ci-and-releases) for local checks and independent review. Only manual dispatch on main with `publish=true` publishes a release after all three platform checks pass; daily validation does not publish. The iPhone app is not a public GitHub release asset.
