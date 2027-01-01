# Threadlane 0.3.2

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install). Blood remains pinned to v0.0.28. The retired Rust app stays on v0.1.84.

- **One project Chat:** a persistent project conversation replaces manually selected Chat threads, with internal session rotation and serialized dispatch. Existing history, decisions and project scope remain tied to the project. On iPhone, switch projects directly in Chat.
- **Compact iPhone Tasks:** active work comes first, recent history is bounded, and task controls and Back are easier to reach. On desktop, verified task-owned merged PRs reconcile stale In review cards; older linked phone views remain conservative. iPhone Settings shows read-only per-machine/provider usage with unknown, stale and unavailable states distinguished; it does not expose provider credentials.
- **More reliable task and review handoffs:** exact PR scope and explicit latest-base resolution, reusable template and inventory handling, cross-worker exact-review handoff, terminal review evidence and archived publication notices are repaired. Failed worker launches report safe OS error categories without leaking private launch context. Existing review and approval gates remain.
- **Safer standalone installer:** existing CLI version probing is bounded and refuses unsafe executable or output shapes. Existing signed-manifest and macOS identity continuity requirements remain.
- **Publication conflict foundation (inactive):** Linux candidate preparation, exact Desktop-owner admission, protected helper/profile checks and preserved retired reservation history are source foundations only. Production invocation, conflict repair, adoption, publication and merge are not enabled by these components. The ordinary verifier remains reader-only by default.

**Compatibility:** board schema 44, linked-board protocol 47 and worker relay protocol 53 are unchanged. Finish or safely checkpoint active work and back up the board before updating. Existing legacy-reservation holds, Mission limits, review and approval requirements remain in force. The public Mac release is ad-hoc signed, not Developer ID notarized. The iPhone client is built and signed separately from the exact release tag.

### Validation before release

Follow [CI and releases](README.md#ci-and-releases); only manual dispatch on main with `publish=true` publishes after all three platform checks pass. Daily validation does not publish. Native synthetic UI/worker fixtures are not evidence of physical iPhone behavior or live provider and GitHub effects. Candidate-only Linux fixtures do not establish production publication authority.
