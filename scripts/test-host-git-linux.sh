#!/bin/sh
# Source-only native Linux host-Git verifier prerequisite. All fixtures and
# compiled helpers are private and disposable. No installation or live board.
set -eu
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || exit 77
src=${1:-"$(dirname "$0")/../blood/host-git-linux"}
src=$(realpath "$src")
root=$(mktemp -d "$HOME/.cache/threadlane-host-git-linux.XXXXXXXX")
trap 'rm -rf -- "$root"' EXIT HUP INT TERM
chmod 700 "$root"
mkdir -m 700 "$root/repo" "$root/home" "$root/empty" "$root/out"
cc -O2 -Wall -Wextra -Werror "$src/launcher.c" -o "$root/threadlane-git-launcher"
cc -O2 -Wall -Wextra -Werror -shared -fPIC "$src/guard.c" -o "$root/threadlane-guard.so"
chmod 700 "$root/threadlane-git-launcher" "$root/threadlane-guard.so"
test "$("$root/threadlane-git-launcher" --version)" = threadlane-host-git-linux-v1
# A separate trusted synthetic helper exercises both post-constructor syscalls.
cat > "$root/probe.c" <<'C'
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>
extern char **environ;
int main(int argc,char **argv) {
    if (argc!=3) return 2;
    char *args[]={"/lib64/ld-linux-x86-64.so.2","/repo/repo-exe",argv[2],NULL};
    if (!strcmp(argv[1],"execve")) execve(args[0],args,environ);
    else if (!strcmp(argv[1],"execveat")) {
        int fd=open(args[0],O_PATH|O_CLOEXEC); if(fd<0)return 3;
        syscall(SYS_execveat,fd,"",args,environ,AT_EMPTY_PATH);
    } else return 2;
    int err=errno; printf("%s denied errno=%d\n",argv[1],err); return err==EPERM?0:4;
}
C
cat > "$root/probe-parent.c" <<'C'
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int argc,char **argv) {
    if(argc!=3)return 2;
    int h[2],a[2]; if(pipe2(h,O_CLOEXEC)||pipe2(a,O_CLOEXEC))return 3;
    pid_t child=fork(); if(child<0)return 3;
    if(!child){int w=fcntl(h[1],F_DUPFD_CLOEXEC,10),r=fcntl(a[0],F_DUPFD_CLOEXEC,10);
        close(h[0]);close(h[1]);close(a[0]);close(a[1]);
        if(w<0||r<0||dup2(w,3)<0||dup2(r,4)<0)_exit(77);
        close(w);close(r);if(setenv("LD_PRELOAD","/threadlane-guard.so",1)<0)_exit(77);
        char *p[]={"/execprobe",argv[1],argv[2],NULL};execv(p[0],p);_exit(77);}
    close(h[1]);close(a[0]);char token[5];int ok=read(h[0],token,5)==5&&!memcmp(token,"TLG1\n",5)&&write(a[1],"Y",1)==1;
    close(h[0]);close(a[1]);int status=0;
    return ok&&waitpid(child,&status,0)==child&&WIFEXITED(status)?WEXITSTATUS(status):77;
}
C
cc -O2 -Wall -Wextra -Werror "$root/probe.c" -o "$root/execprobe"
cc -O2 -Wall -Wextra -Werror "$root/probe-parent.c" -o "$root/probe-parent"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" init -q -b main
printf 'fixture bytes\n' > "$root/repo/a.txt"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" -c user.name=Fixture -c user.email=fixture@localhost add a.txt
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" -c user.name=Fixture -c user.email=fixture@localhost commit -qm Fixture
cp /usr/bin/touch "$root/repo/repo-exe"
head=$(env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" rev-parse HEAD)
blob=$(env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" rev-parse HEAD:a.txt)
printf 'synthetic sentinel\n' > "$root/private"
config=$(sha256sum "$root/repo/.git/config" | cut -d' ' -f1)
# Deliberately mount shell and test executable only in this fixture, to prove
# their availability in controls and refusal after the real guard is armed.
box() {
    /usr/bin/bwrap --unshare-user --unshare-pid --unshare-ipc --unshare-net --as-pid-1 --new-session --die-with-parent \
        --dir /usr --dir /usr/bin --dir /etc --ro-bind /usr/lib /usr/lib --ro-bind /usr/lib64 /usr/lib64 \
        --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
        --ro-bind /usr/bin/git /usr/bin/git --ro-bind /usr/bin/dash /usr/bin/dash --symlink dash /usr/bin/sh \
        --ro-bind /usr/bin/touch /usr/bin/touch --ro-bind /etc/ld.so.cache /etc/ld.so.cache \
        --dev /dev --proc /proc --tmpfs /tmp --ro-bind "$root/repo" /repo --ro-bind "$root/empty" /empty \
        --bind "$root/out" /out --ro-bind "$root/threadlane-git-launcher" /threadlane-git-launcher \
        --ro-bind "$guest_guard" /threadlane-guard.so --ro-bind "$root/execprobe" /execprobe --ro-bind "$root/probe-parent" /probe-parent \
        --clearenv --setenv HOME /empty --setenv PATH /usr/bin --chdir /repo "$@"
}
guard="$root/threadlane-guard.so"; guest_guard=$guard
for kind in execve execveat; do
    box /execprobe "$kind" "/out/$kind-positive"
    test -f "$root/out/$kind-positive"
    box /probe-parent "$kind" "/out/$kind-denied"
    test ! -f "$root/out/$kind-denied"
done
# Exact trusted launcher must produce the supervisor proof and no extra stderr.
box /threadlane-git-launcher /repo head '' > "$root/out/head" 2> "$root/out/head.err" || { cat "$root/out/head.err" >&2; exit 1; }
test "$(cat "$root/out/head")" = "$head"
test "$(cat "$root/out/head.err")" = threadlane-linux-git-guard-v1
box /threadlane-git-launcher /repo blob "$blob" > "$root/out/blob" 2> "$root/out/blob.err"
test "$(cat "$root/out/blob")" = 'fixture bytes'
test "$(cat "$root/out/blob.err")" = threadlane-linux-git-guard-v1
for kind in config index others top common branch roots; do
    box /threadlane-git-launcher /repo "$kind" '' > "$root/out/$kind" 2> "$root/out/$kind.err"
    test "$(cat "$root/out/$kind.err")" = threadlane-linux-git-guard-v1
done
# No arbitrary subcommand or direct unconfined use. Missing guard proof fails.
if box /threadlane-git-launcher /repo status ''; then exit 1; fi
if "$root/threadlane-git-launcher" "$root/repo" head ''; then exit 1; fi
: > "$root/invalid.so"; guest_guard="$root/invalid.so"
if box /threadlane-git-launcher /repo head '' > "$root/out/invalid" 2> "$root/out/invalid.err"; then exit 1; fi
if grep -Fx threadlane-linux-git-guard-v1 "$root/out/invalid.err"; then exit 1; fi
# A valid ELF without the trusted constructor can be accepted by the loader.
# Prove absence of handshake is never accepted and that the fixed scrubbed
# builtins do not execute repo-selected fsmonitor/filter scripts in this case.
printf '%s\n' 'int inert(void) { return 0; }' > "$root/inert.c"
cc -O2 -Wall -Wextra -Werror -shared -fPIC "$root/inert.c" -o "$root/inert.so"
chmod 700 "$root/inert.so"
printf '#!/bin/sh\n/usr/bin/touch /out/missing-guard-marker\n' > "$root/repo/marker.sh"
chmod 755 "$root/repo/marker.sh"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" config core.fsmonitor /repo/marker.sh
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" config filter.evil.clean /repo/marker.sh
printf '*.txt filter=evil\n' > "$root/repo/.gitattributes"
guest_guard="$root/inert.so"
for kind in head config index; do
    if box /threadlane-git-launcher /repo "$kind" '' > "$root/out/inert-$kind" 2> "$root/out/inert-$kind.err"; then exit 1; fi
    if grep -Fx threadlane-linux-git-guard-v1 "$root/out/inert-$kind.err"; then exit 1; fi
done
test ! -f "$root/out/missing-guard-marker"
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" config --unset core.fsmonitor
env -i HOME="$root/home" PATH=/usr/bin /usr/bin/git -C "$root/repo" config --unset filter.evil.clean
# Config writes can reorder non-semantic lines; freeze the post-fixture bytes.
config=$(sha256sum "$root/repo/.git/config" | cut -d' ' -f1)
guest_guard=$guard
# The actual namespace makes even unguarded Git writes or external reads fail.
if box /usr/bin/git -C /repo config core.syntheticMarker no; then exit 1; fi
if box /usr/bin/git -C /repo hash-object --no-filters "$root/private"; then exit 1; fi
test "$(sha256sum "$root/repo/.git/config" | cut -d' ' -f1)" = "$config"
printf 'PASS: fixed Linux Git launcher, guarded pre-main handshake, direct loader execve/execveat denied, missing guard rejected, readonly/network namespace profile\n'
