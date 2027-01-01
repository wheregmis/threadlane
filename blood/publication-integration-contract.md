# Trusted exact-base publication integration (first component unactivated)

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

## First unactivated Linux candidate preparation component

The repository now contains a private, deliberately unactivated first Linux
slice that prepares, but never adopts or publishes, an isolated candidate:

- `blood/host-git-linux/candidate.c` is a separate source-only candidate
  launcher version (`threadlane-publication-candidate-linux-v1`) reusing the
  pinned pre-main guard, Git, loader and bwrap identities. It requires a
  canonical `/home` source mounted read-only, a canonical private allocation
  root mounted read-only, exactly one candidate directory mounted writable,
  read-only namespace/tools and the exact guard handshake. Its fixed operation
  allowlist uses Git plumbing only (`merge-tree`, `read-tree`,
  `commit-tree`, `update-ref`, tree/ancestry/entry/blob reads) with a fresh,
  strictly validated config, scrubbed environment, Landlock exec restriction,
  seccomp exec denial, no network, no hooks/filters/external helpers and no
  arbitrary Git command, shell or path input.
- `blood/publication_candidate.blood` contains the private admission and
  preparation entry point. It verifies the existing exact task-owned branch,
  start/head/base and `ReviewProof` through the existing confined station
  capture (including clean manifest, object store, admin and origin digest),
  validates the exact target commit tree with the same bounded manifest rules
  as the author, refuses dirty/stale/unowned/forked/symlinked sources, missing
  or unsupported target commits, busy task-tree lock, existing candidate or
  receipt (no replay), and allocates an exclusive private candidate with a
  recorded directory identity. Immutable objects are imported with
  descriptor-relative no-follow exclusive writes. The trusted helper, guard,
  reader launcher, Git, loader and bwrap hashes and protected file shapes are
  revalidated at every helper operation barrier. Clean results validate the
  exact merged-tree manifest and candidate materialization, then store
  verified two-parent commits with exact ordered parents `(author head, target
  SHA)`, tree and containment. Conflicts retain the original author `HEAD`,
  exact target `MERGE_HEAD`, unmerged index stages, conflict-marker files from
  the exact conflict tree, named conflict paths and a durable receipt marked
  unverified, unreviewed, unadopted and without publication authority.
  Conflict files are written through exclusive same-directory temporary files
  and atomic rename; no existing path or linked sentinel inode is truncated or
  written. Receipts are published exclusively without clobbering an existing
  name and bind the candidate directory identity. Source identity is rechecked
  before and after preparation; the original worktree, branch and refs are
  never written.
- `PUBLICATION_CANDIDATE_ENABLED` is `false`. There is no CLI, relay action,
  owner UI, worker ticket, approval consumption, adoption, publication, merge
  or onboarding caller. The candidate launcher is not compiled into the
  installed helper provisioning profile yet.
- Native synthetic fixtures cover clean and content-conflict branches, exact
  parents, original source/refs/files unchanged, retained conflicts and no
  replay, dirty/unowned/forked/symlink/locked/missing-target/external-helper
  refusal, target-only unsupported symlink/gitlink manifests, candidate
  parent/source mount escapes, tampered candidate config, missing guard proof,
  altered helper/guard barrier refusal, hardlink/symlink sentinel-safe atomic
  conflict replacement, exclusive receipt identity/no-clobber and
  arbitrary-operation denial.

Concrete remaining requirements before any activation or publication:

1. Bind a native owner-authorized action to an active owner-managed task/run
   and actor identity, existing approval scope, repository/station proof and
   fresh live target (`ls-remote`/preflight) with bounded target refresh and
   fail-closed handling of changed target/actor/owner/fork/ambiguous cases.
2. Extend sealed provisioning/install/pinning to compile, hash and install
   the separate candidate helper alongside the reader profile; no live worker
   or release has been modified.
3. Implement an authorized editor mount/materialization that exposes only
   candidate source files and never `.git`, plus a trusted checkpoint that
   owns staging and merge metadata, validates exact parent identity and
   rejects unresolved/control modifications. Conflict shapes beyond the tested
   content conflict (for example delete/modify, rename/rename or add/add) need
   explicit native coverage before activation.
4. Implement separate explicit owner-authorized adoption with expected old
   head/target and current proof revalidation, fast-forward only, no force
   push, preserving recoverable history, discarding old publication consent
   and requiring fresh independent review/tests/publication consent.
5. Wire the conflict halt to this workflow, bounded stop/cleanup retention for
   failed/stopped candidates, and obtain fresh pinned native testing and
   independent review before publication.

Acceptance must demonstrate actual conflicting and clean synthetic branches,
exact two-parent integration, original branch/files/refs unchanged, stale base
and author rejection, no shell/filter/driver/network/alias escapes, retained
stopped or failed candidates, no replay after restart, explicit reviewed adoption
and fresh publication consent. Existing publication conflict tests continue to
require no push and no approval bypass.
