# Confined Local Git reader (prerequisite only)

This module is private and uninvoked by public commands, the hub, workers or
agents. It does not authorize a capture, write a workflow receipt, execute a
candidate command, or change project policy. It is a narrowly tested missing
prerequisite, not a host-check feature. The independent owner/claim/executor
boundary and actual compiler/test command isolation remain separate work.

The initial macOS profile supports one canonical local SHA-1 repository and
its existing owned worktree, the real Xcode Git executable, ordinary regular
100644/100755 files and ASCII paths. The reader uses only fixed builtins under
a deny-by-default sandbox that permits that Git executable and no shell,
source writes or networking. It rejects includes, filters, unknown Git
configuration, alternate object stores, nonstandard object formats, shallow repositories, symlinked object/pack/admin directories, hardlinked Git object/admin files, Gitlinks,
symlinks, path/case collisions, hardlinks in the checked-out files, dirty
index or contents, and untracked files including ignored files. There is no
fallback to ambient Git, `git status`, linked Git checkout or a shell script.
A false rejection is preferable to calling unsupported Git features safe.

The raw commit, recursive tree and all blob object identities are checked
from object bytes. Fresh materialization uses exclusive descriptor-relative
writes in a private directory; it copies bytes only (no Git administration,
object-store links or symlink recreation). Station-proof version 2 is shared
by ordinary checkout and the confined reader. It binds the stable regular
worktree `.git` pointer's nanosecond modification/change timestamps in addition
to device and inode, so rapid recreation with reused inodes cannot stand in for
old evidence. Missing timestamps are refused. Older inode-only proofs cannot
be accepted as exact; inspect retained work and obtain fresh stage/review
evidence instead. This is an observed filesystem identity, not an attestation
against a compromised station or filesystems with coarse timestamp resolution.
The reader
checks branch ownership, exact baseline/start/head, ancestry, source identity
and clean manifest before and after capture. Reciprocal absolute `.git` and
registered admin pointers, common directory, regular single-link Git metadata
and object-store topology are independently observed, with a stronger admin
fingerprint for the eventual receipt. Relevant common/main and worker HEAD
and loose or packed refs are frozen as well; split indexes and unsupported
ref/config aliases are refused. A single monotonic capture budget limits
all reader subprocesses collectively to 120 seconds, no more than 1,024
commands and 80 MiB of combined output, with bounded object-store metadata and
manifest traversal. Exhaustion is a failed capture with an explicit reason. It deliberately cannot protect
against an unconstrained same-user process that edits a trusted binary,
board or source concurrently between observations; do not treat it as owner
authentication or a defense against a compromised host. A future owner-bound
caller must run the capability probes, freeze inputs, use a fresh tree per
command, isolate execution and independently validate its actual receipts.

## Uninvoked Linux adapter

The private Linux x86-64 adapter uses the same source reader and aggregate
budget, with canonical `/home` roots, a minimal read-only bubblewrap namespace,
no network, a fixed compiled Git launcher, and a trusted pre-main guard.
The launcher sanitizes the environment, closes inherited descriptors, restricts
Landlock execution to system Git and its required ELF interpreter, and permits
only the same enumerated fixed Git builtins. Allowing the interpreter alone is
**not** an executable allowlist: it can run other ELF files as data. The guard
therefore installs a no-new-privileges, TSYNC seccomp filter denying `execve`
and `execveat` (including x32 aliases) before Git main. The constructor and
supervisor communicate over private descriptors; the supervisor emits exactly
one handshake before acknowledging the guard and the adapter refuses any
result without that exact stderr proof. Do not treat this proof of confinement
as evidence that a test/report passed or as a workflow approval.

The adapter takes an explicit trusted provisioning profile pinning the launcher,
guard, system Git, loader and bwrap SHA-256 identities plus the fixed launcher
version. The expected hashes must originate from an owner-installed trusted
build, not from arbitrary worker/model-supplied files. There is no runtime
fallback or agent-provided `LD_PRELOAD`. The fixture constructs the profile only
from independently compiled disposable test helpers with explicit private
non-group-writable permissions (the fixture sets mode 0700, regardless of umask). The native C fixture script
`../scripts/test-host-git-linux.sh` builds and verifies the private helper on a
real unprivileged Linux host; the Blood native fixture additionally needs
explicit `THREADLANE_HOST_GIT_LINUX_TEST_TOOLS` and
`THREADLANE_HOST_GIT_LINUX_TEST_ROOT` disposable paths. No helper is installed,
packaged or invoked in production by this slice. Authenticated owner capture,
trusted provisioning/package integration and candidate execution/receipt
validation remain required before enabling the feature.

The supervisor handshake proves that the expected pre-main guard ran before
accepted Git output. Missing/invalid preload is rejected; a valid but wrong
ELF library could cause the dynamic loader to continue into trusted Git before
the absent handshake is detected. This is not proof that Git main never ran.
The fixed launcher performs a basic ELF preflight, explicitly nulls stdin and
closes inherited descriptors; the trusted adapter must pin and seal the actual
launcher/guard/Git/loader artifacts in read-only mounts. Even in a no-handshake
failure only fixed read-only Git builtins with scrubbed config are permitted;
no candidate command or publication authority is present. The private reader
rejects all output without the exact supervisor proof.

### Owner-operated Linux verification

Install the matching released Threadlane desktop and Linux worker first. The
station must already be enrolled as an owned SSH worker, with the exact project
mapping; the initial verifier supports a direct `user@host[:port]` account
and one already trusted host key and one selected local SSH identity. It does
not trust a new host, use Cloud, or use an ordinary agent ticket.

On the trusted station, obtain the official Blood 0.0.28 release archive and
its verified checksum independently, install that exact trusted toolchain, and
keep the exact released worker binary, its trusted release checksum, and the
clean matching Threadlane source checkout. Run the operator-only helper there:

```sh
python3 scripts/provision-verifier-linux.py \
  --node YOUR_ENROLLED_STATION \
  --worker /absolute/path/to/released/threadlane \
  --worker-sha256 VERIFIED_RELEASE_WORKER_SHA256 \
  --toolchain /absolute/path/to/official/blood-0.0.28 \
  --toolchain-archive /absolute/path/to/official/blood-0.0.28.tar.gz \
  --toolchain-archive-sha256 VERIFIED_OFFICIAL_ARCHIVE_SHA256
```

This verifies the release/source stamp, fixed Blood compiler digest and
operator-supplied official archive digest, compiles the protected Linux
reader, and asks the exact worker to bind the fixed profile under its
supervisor lock. It never starts a verifier or agent, changes the worker's
project map, or replaces a profile when a previous attempt is unresolved.
The account remains responsible for trusting the installed toolchain and
native dependencies; the archive checksum is not an attestation of every
installed file. No protection is claimed against another unrestricted
process running as this same station or hub UID.

From desktop Workflows, select a completed exact stage and the fixed Root
workspace or Blood package scope. Preview shows the full commit, resolved
station address and pinned host-key fingerprint. Confirming allows just one
attempt. The three bounded check/lint/native-test command observations are
shown separately from the normal independent reviewer verdict. Reported test
counts are observations rather than authenticated coverage; they do not
approve, merge, advance the workflow, or grant permissions. Cancel requests
do not claim quiescence until a terminal station response; the fixed Git
capture may take up to 120 seconds to return. Lost execution remains Unknown
and blocks another attempt until safely reconciled. No automatic retry is
enabled. Process limits are per applicable real UID, not aggregate per-job
CPU, memory, or worker-wide availability guarantees.

Stored exact approvals and station tombstones are private and bounded; the
initial station caps retained nonce records at 128. At capacity, the station
refuses another attempt or profile replacement until a separate safe owner-led
archival/rekey/reset procedure is available. Never delete a live, unknown, or
spent nonce journal to enable another attempt. Version-matched
desktop, Linux worker and phone builds are required for this release; the
owner verification action is native desktop only.

Verifier approvals and unresolved attempts belong only to their original board.
Exporting or deleting that Space waits until its verification is settled and
acknowledged. Imported and recovered copies receive no verifier authorization;
the original board remains responsible for any outstanding station attempt.

Mac resolves only the fixed /Applications/Xcode.app Git alias to a canonical
Xcode.app or numeric Xcode_<version>.app Developer executable. Both the
exec literal and Developer read scope use that same canonical path; an
unsupported target is refused rather than using PATH or xcode-select.
