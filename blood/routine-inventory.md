# Issue inventory results

The hub applies the inventory form to routine goals containing “issue” and
either “inventory” or “paginate”, ignoring case. Other routines can mark an
explained result partial with the same terminal routine-result form they use
for blockers. The process exit and the objective result remain separate.

For inventory goals the hub asks GitHub CLI to paginate open issues. It
stores the returned numbers in groups of 100, alongside update timestamps
and IDs without labels. These groups describe coverage, not API cursors.
A failed read, duplicate ID or the 10,001-row safety limit leaves the scan
incomplete. The short list of titles in the prompt is only a preview.

Return an inventory object as the message, before any normal approval block.
For example, an interrupted check could report

```json
{
  "items": [
    {"issue": 10, "checked": "Owned, PR #15 awaits CI", "labels": "verified"},
    {"issue": 11, "skipped": "Cannot read the linked pull request"}
  ],
  "review": "PR #15 pending, local run 91 failed to start",
  "blocked": "Restore access to the linked repository before retrying"
}
```

The hub compares IDs with the prior run of the same routine and goal.
Absence from a complete scan does not establish why an issue disappeared.
Retry unfinished carries checked evidence forward only for stable IDs and
timestamps. Review and per-issue explanations are agent observations.
A count or bare unchanged marker never closes an inventory.

## Integration with #1214

Use the existing structured label action. The hub links each matching
issue to the publication run inside the same transaction. The report
cannot supply its own proposal number. Pending approvals stay visible.
Verify label coverage against the next scan before reporting success.
The inventory code neither selects labels nor applies them.

## Integration with #1215 and #1207

Return one issue and evidence with its canonical URL, or explain in
handoff why none qualify. A scheduled finding with all other objectives
complete can use the existing approved binding and admission checks.
Manual retries cannot launch workflows. An unbound finding remains partial.
Only a committed workflow copy and first run provide a receipt. The
inventory code leaves binding, capacity, eligibility and deduplication
decisions with the workflow implementation.
