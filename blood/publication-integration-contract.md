# Trusted exact-base publication integration (not implemented)

A publication conflict is not a provider failure. The trusted worker has
verified that the exact author and remote base commits are available, and ordinary publication must
stop without push or merge. The agent's sandbox protects Git metadata. Do not
solve this by broadening `.git`, network, shell, or GitHub write permissions,
by copying files without the merge ancestry, or by accepting a WIP draft as
resolved.

The following is the implementation contract for a future owner-controlled
local integration operation. It is not a command, setting, feature claim or
permission grant.

1. Admit only an active, owner-managed ordinary single-repository task on its
   original station. Bind the task/run, repository identity, original worktree
   proof, current clean author head, exact target branch and fresh target SHA
   from the trusted publication preflight. Acquire the same task-tree lock.
   Refuse absent/stale proof, dirty/unknown jobs, guest or linked repository
   cases, or another candidate already in progress; retain existing work.
2. Allocate a bounded, separately owned private candidate with its own Git
   administration and object storage. Import only verified immutable objects
   through nofollow/exclusive reads and writes, not mutable alternates,
   hardlinks, source hooks/config, shell or arbitrary Git commands. Check source
   identity, clean checkout and exact target again before and after preparation.
3. Run fixed Git plumbing with a scrubbed environment, no external helpers,
   hooks, filters, custom merge drivers or network. Require exact ordered
   parents (author head, target SHA). A clean mechanical merge is an unverified
   candidate; a conflict is an isolated state with named unresolved files,
   original HEAD and exact MERGE_HEAD, not a completed merge.
4. Allow an authorized sandboxed editor to change only candidate files, never
   Git administration. A trusted checkpoint owns staging and merge metadata;
   it must reject changed parent/control state or unresolved files. Require
   completion evidence, exact local checks and independent review of the new
   candidate. Never automatically resolve substantive conflicts or claim that
   removing markers is proof of correct conflict resolution.
5. Adoption is a separate, exact, owner-authorized fast-forward decision.
   Recheck the original clean author branch/head, station identity, reviewed
   candidate SHA/tree and current target. Any uncertainty, change or stop leaves
   the original untouched; no destructive cleanup or force push. Discard old
   publication consent and require fresh review/approval for the new exact
   branch head. No publication or merge is implicit in local integration.

The existing confined Mission Train helper can prepare a private candidate on
Mac. The Linux host-Git launcher currently enforces read-only mounts and a
fixed read-only operation set; the Linux verifier sandbox has no durable
writable candidate Git mount. Extending either requires a separately pinned
candidate-only operation set, sealed launcher/guard and exact mount identity,
network/executable confinement, bounded lifecycle and native negative tests.
Neither is an authorized or installed cross-platform conflict editor today.

Acceptance must demonstrate actual conflicting and clean synthetic branches,
exact two-parent integration, original branch/files/refs unchanged, stale base
and author rejection, no shell/filter/driver/network/alias escapes, retained
stopped or failed candidates, no replay after restart, explicit reviewed adoption
and fresh publication consent. Existing publication conflict tests continue to
require no push and no approval bypass.
