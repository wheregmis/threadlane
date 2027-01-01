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
object-store links or symlink recreation). The existing station-proof encoding
is shared without changing its existing production behavior. The new reader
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
