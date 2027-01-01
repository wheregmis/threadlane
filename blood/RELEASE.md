# Threadlane 0.3.1

For Apple silicon Macs and Linux. [Installation instructions](https://github.com/wheregmis/threadlane#install). Blood remains pinned to v0.0.28. The retired Rust app stays on v0.1.84.

- **Exact GitHub receipt delivery:** a remote-effect recheck is separate from the initial one-time batch approval. The hub requires the exact prior delivered, receipt-bound batch decision and revalidates current authority immediately before recording the worker answer in its local spool. Replayed requests, changed or expired receipts, revoked authority and out-of-order effects do not gain a new grant. This is local authorization and delivery evidence, not confirmation that an SSH worker executed an effect or that GitHub accepted it. Manual owner questions and independent review gates remain unchanged.

**Compatibility:** board schema 44, linked-board protocol 47 and worker relay protocol 53 are unchanged. Finish or safely checkpoint active work and back up the board before updating. The existing 0.2.9 legacy-reservation holds, 0.3.0 Mission limits, and macOS signing identity continuity requirements remain in force. The public Mac release is ad-hoc signed, not Developer ID notarized. The iPhone client is built and signed separately from the exact release tag.

### Validation before release

Receipt lifecycle regressions exercise local spool authorization and delivery with synthetic worker requests. They are not evidence of a live remote GitHub effect. Follow [CI and releases](README.md#ci-and-releases); only manual dispatch on main with `publish=true` publishes after all three platform checks pass. Daily validation does not publish.
