# Trusted exact-base publication integration (unactivated source slices)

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
  or onboarding caller. Default verifier provisioning is reader-only; the
  candidate launcher is compiled only through the explicit opt-in profile,
  and production candidate invocation remains unavailable until its immutable
  invocation/directory-identity prerequisites are implemented.
- Native synthetic fixtures cover clean and content-conflict branches, exact
  parents, original source/refs/files unchanged, retained conflicts and no
  replay, dirty/unowned/forked/symlink/locked/missing-target/external-helper
  refusal, target-only unsupported symlink/gitlink manifests, candidate
  parent/source mount escapes, tampered candidate config, missing guard proof,
  altered helper/guard barrier refusal, hardlink/symlink sentinel-safe atomic
  conflict replacement, exclusive receipt identity/no-clobber,
  arbitrary-operation denial, and disposable fixture `--sandbox` invocation
  checks. They are not production invocation authority.

## Second unactivated Linux source slice: owner admission and sealed helper profile

The second source-only slice remains private and unactivated; there is still
no CLI, relay action, owner UI, worker ticket, approval consumption, adoption,
publication, merge or onboarding caller. `PUBLICATION_CANDIDATE_ENABLED` stays
`false`.

- `blood/publication_candidate.blood` contains a private
  `publication_candidate_admit` entry for a bounded owner-managed prepare
  request. It requires exact native Desktop decision provenance from the
  existing decision journal (`decisions.source == "Desktop"`, exact canonical
  question, `allow`, not automatic/reviewer, delivered, current scope, not
  expired or superseded); there is no caller-supplied origin enum, denylist or
  generic Option path. It requires an active ordinary single-repository task,
  the exact latest completed owner-started author run with matching
  actor/role/model/station, the exact author outcome head and `ReviewProof`,
  and the existing exact clean station capture. It binds durable hashed
  Space, station, board and installed helper profile identities in the
  request, binding, reservation and receipt, and refuses cross-Space, wrong
  station, changed board or changed profile identities before any network or
  reservation. The repository origin is normalized only from accepted
  credential-free canonical GitHub forms to one canonical `git@github.com:`
  form and bound by digest; userinfo/tokens, alternate transports, queries,
  fragments and extra path segments are refused rather than silently
  stripped. It requires an owner-pinned `PublicationRemoteTransport`
  (pinned Git and optional pinned SSH with hashes) and runs it under a
  scrubbed `env -i` policy with hooks, fsmonitor, credential helper, signing
  and protocol policy fixed. A pinned SSH executable is passed as literal
  `GIT_SSH` with the simple variant, not a shell-interpreted command string.
  Ambient `GIT_SSH_COMMAND`, `GIT_SSH`, global config and the generic
  `merge_git` transport are never used for remote publication
  admission. When no installed pinned transport profile is present, live
  remote admission fails closed and is deferred.
- Every task turn except the exact completed author run, including a live or
  claimed run, queued continuation, pending publication or unknown status, is
  refused in the same admission transaction. All durable checks and the
  reservation absence check are prechecked before any network observation.
  Remote origin, target branch and fetched object are freshly verified through
  the pinned transport. Reservation insertion is an atomic transaction that
  recomputes the trusted station clock and rereads exact revocation, actor,
  board and reservation state; after the last external observation a final
  transaction recomputes the trusted clock and rereads revocation, actor,
  board and reservation equality before preparation mutation. Failed and
  completed reservations and candidate directories are retained; replay of
  the same or another request for that tree is refused. Copied/imported or
  restored reservations are retired into protected
  `publication-candidate-retired:` history keys rather than deleted. The key
  marks retirement; original raw request, state and result bytes are preserved
  exactly, active replay keys removed, and the original board/source history
  left untouched. Results still mark the
  candidate unverified, unreviewed, unadopted and without publication
  authority.
- `blood/host-git-linux/candidate.c` keeps its source-only `--sandbox`
  fixture invocation for disposable native tests. Production publication
  candidate invocation remains inactive/unavailable: the current Blood exec
  ABI cannot pass verified file descriptors or prove an immutable outer
  invocation and actual directory identity, so `PUBLICATION_CANDIDATE_INVOCATION_SEALED`
  is `false` and production admission refuses the installed candidate helper
  before any operation. Prerequisites are a write-sealed helper snapshot
  execution path and directory mounts bound by opened directory descriptors
  (not mutable launcher or directory paths); the sandbox must not be relaxed
  to compensate. Only disposable locally constructed fixture profiles
  (`fixture_only`) exercise the preparation phase, and installed station
  profiles reject that fixture flag. `publication_candidate_tools_problem`
  and every helper operation barrier still validate protected profile and
  installed identities.
- `scripts/provision-verifier-linux.py` is reader-only by default and does
  not compile or require the candidate helper. An explicit
  `--include-publication-candidate` opt-in compiles
  `threadlane-candidate-launcher` and includes the optional pinned
  `candidate` profile field in the same exact-build private folder. The
  worker `VerifyProvision` schema accepts old profiles without the field;
  optional candidate validation is separate from normal reader verifier
  provisioning. An absent candidate field, or a well-formed optional
  candidate profile with stale or invalid identity, does not disable normal
  reader verifier provisioning, checks or stations. Malformed profile JSON or
  an invalid overall schema remains rejected. Even an
  opt-in candidate profile has no production invocation authority until the
  prerequisites above are implemented. No live worker, release, station
  profile or installed helper was changed or activated by this slice.
- Native Linux fixtures cover clean and conflict candidate binding, exact
  request/receipt/reservation identity, exact native Desktop provenance spoof
  refusal, missing/invalid owner-pinned transport and credential/ambient
  transport spoof refusal, cross-Space/wrong-station/wrong-board/profile
  identity refusal, missing/non-owner/automatic/undelivered/widened/expired/
  revoked/archived/paused/unlinked/pull-base/non-ordinary/actor/station/role-
  scope refusals, expiry/revocation/concurrent-reservation mutation during
  transport I/O, moved remote target, fork and ambiguous push destinations,
  dirty source, stale proof, unsupported target manifest, transactional
  post-reservation recheck via a competing board write, retained refused
  reservation and no replay, and copied-receipt retirement with preserved
  history in Space import and recovery restore. The worker fixture also
  proves invalid optional candidate profiles do not disable reader
  provisioning. The C helper test script proves the disposable fixture
  host invocation, descriptor-bound tool identity, tampered/symlink guard
  refusal and no source/outer write.

Concrete remaining requirements before any activation or publication:

1. Implement the production immutable candidate invocation prerequisite:
   execute a write-sealed helper snapshot and bind actual source, candidate
   parent, candidate and empty directory identities by opened descriptors,
   with no mutable launcher path or path-based directory mounts; add native
   negative fixtures before setting `PUBLICATION_CANDIDATE_INVOCATION_SEALED`.
2. Install and pin an owner-controlled publication remote transport profile
   (and enable the candidate helper profile through the explicit opt-in
   provisioner) only through an independently verified owner-only station
   install with compatibility/rollback. No live helper or profile has been
   installed by this slice.
3. Wire a real native owner gesture/action, preview and exact decision card to
   the private admission entry, and prove that linked, phone, agent, raw
   option, CLI and relay paths cannot allocate it. The current slice has no
   caller and no live approval consumption.
4. Implement an authorized editor mount/materialization that exposes only
   candidate source files and never `.git`, plus a trusted checkpoint that
   owns staging and merge metadata, validates exact parent identity and
   rejects unresolved/control modifications. Conflict shapes beyond the tested
   content conflict (for example delete/modify, rename/rename or add/add) need
   explicit native coverage before activation.
5. Implement separate explicit owner-authorized adoption with expected old
   head/target and current proof revalidation, fast-forward only, no force
   push, preserving recoverable history, discarding old publication consent
   and requiring fresh independent review/tests/publication consent.
6. Wire the conflict halt to this workflow, bounded stop/cleanup retention for
   failed/stopped candidates, and obtain fresh pinned native testing and
   independent review before publication.

Acceptance must demonstrate actual conflicting and clean synthetic branches,
exact two-parent integration, original branch/files/refs unchanged, stale base
and author rejection, no shell/filter/driver/network/alias escapes, retained
stopped or failed candidates, no replay after restart, explicit reviewed adoption
and fresh publication consent. Existing publication conflict tests continue to
require no push and no approval bypass.
