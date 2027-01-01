/* Source-only Linux host-Git runner. It has no board access or authority.
 * Launch only within the separately verified read-only bwrap namespace. */
#define _GNU_SOURCE
#include <errno.h>
#include <elf.h>
#include <fcntl.h>
#include <linux/landlock.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#if !defined(__x86_64__) || !defined(SYS_landlock_create_ruleset) || !defined(SYS_close_range)
#error "Host Git verifier confinement is initially Linux x86-64 only"
#endif

#define GIT "/usr/bin/git"
#define LOADER "/lib64/ld-linux-x86-64.so.2"
#define GUARD "/threadlane-guard.so"
#define VERSION "threadlane-host-git-linux-v1"
#define HANDSHAKE "threadlane-linux-git-guard-v1\n"

static int hex_oid(const char *s) {
    if (strlen(s) != 40) return 0;
    for (size_t i = 0; i < 40; ++i)
        if (!((s[i] >= '0' && s[i] <= '9') || (s[i] >= 'a' && s[i] <= 'f'))) return 0;
    return 1;
}

/* No option, shell, subcommand or revision can pass through unchecked. */
static int git_args(char **out, const char *work, const char *kind, const char *oid, char *left, char *right) {
    if (work[0] != '/' || !strcmp(work, "/") || strpbrk(work, "\r\n") ||
        strstr(work, "/../") || strstr(work, "/./") || !strcmp(work + strlen(work) - 1, "/")) return 0;
    int n = 0;
#define PUSH(s) out[n++] = (char *)(s)
    PUSH(GIT); PUSH("-C"); PUSH(work);
    PUSH("-c"); PUSH("core.hooksPath=/dev/null");
    PUSH("-c"); PUSH("core.fsmonitor=false");
    PUSH("-c"); PUSH("submodule.recurse=false");
    PUSH("-c"); PUSH("core.commitGraph=false");
    PUSH("-c"); PUSH("core.multiPackIndex=false");
    if (!*oid && !strcmp(kind, "config")) { PUSH("config"); PUSH("--local"); PUSH("--no-includes"); PUSH("--null"); PUSH("--list"); }
    else if (!*oid && !strcmp(kind, "head")) { PUSH("rev-parse"); PUSH("--verify"); PUSH("HEAD"); }
    else if (!*oid && !strcmp(kind, "index")) { PUSH("ls-files"); PUSH("--stage"); PUSH("-z"); }
    else if (!*oid && !strcmp(kind, "others")) { PUSH("ls-files"); PUSH("--others"); PUSH("-z"); }
    else if (!*oid && !strcmp(kind, "top")) { PUSH("rev-parse"); PUSH("--show-toplevel"); }
    else if (!*oid && !strcmp(kind, "common")) { PUSH("rev-parse"); PUSH("--path-format=absolute"); PUSH("--git-common-dir"); }
    else if (!*oid && !strcmp(kind, "branch")) { PUSH("symbolic-ref"); PUSH("--quiet"); PUSH("HEAD"); }
    else if (!*oid && !strcmp(kind, "roots")) { PUSH("rev-list"); PUSH("--max-parents=0"); PUSH("HEAD"); }
    else if (!*oid && !strcmp(kind, "origin")) { PUSH("remote"); PUSH("get-url"); PUSH("origin"); }
    else if (!strcmp(kind, "ancestor") && strlen(oid) == 81 && oid[40] == ':') {
        memcpy(left, oid, 40); left[40] = 0; memcpy(right, oid + 41, 40); right[40] = 0;
        if (!hex_oid(left) || !hex_oid(right)) return 0;
        PUSH("merge-base"); PUSH("--is-ancestor"); PUSH(left); PUSH(right);
    } else if ((!strcmp(kind, "commit") || !strcmp(kind, "tree") || !strcmp(kind, "blob")) && hex_oid(oid)) {
        PUSH("cat-file"); PUSH(kind); PUSH(oid);
    } else return 0;
    out[n] = NULL;
    return 1;
#undef PUSH
}

static int allow_exec(int rules, const char *path, int flags) {
    int fd = open(path, O_PATH | O_CLOEXEC | flags);
    struct stat st;
    if (fd < 0) return 0;
    if (fstat(fd, &st) < 0 || !S_ISREG(st.st_mode) || (st.st_mode & 022)) { close(fd); return 0; }
    struct landlock_path_beneath_attr rule = { .allowed_access = LANDLOCK_ACCESS_FS_EXECUTE, .parent_fd = fd };
    int ok = syscall(SYS_landlock_add_rule, rules, LANDLOCK_RULE_PATH_BENEATH, &rule, 0) == 0;
    close(fd);
    return ok;
}

static int restrict_exec(void) {
    if (syscall(SYS_landlock_create_ruleset, NULL, 0, LANDLOCK_CREATE_RULESET_VERSION) < 1) return 0;
    struct landlock_ruleset_attr attr = { .handled_access_fs = LANDLOCK_ACCESS_FS_EXECUTE };
    int rules = syscall(SYS_landlock_create_ruleset, &attr, sizeof(attr), 0);
    if (rules < 0) return 0;
    /* Dynamically linked Git needs the interpreter; the pre-main seccomp
     * guard is mandatory because a loader alone could execute repo ELF data. */
    int ok = allow_exec(rules, GIT, O_NOFOLLOW) && allow_exec(rules, LOADER, 0) &&
        prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0 && syscall(SYS_landlock_restrict_self, rules, 0) == 0;
    close(rules);
    return ok;
}

static void child_exec(char **argv, int hello[2], int ack[2]) {
    int writefd = fcntl(hello[1], F_DUPFD_CLOEXEC, 10);
    int readfd = fcntl(ack[0], F_DUPFD_CLOEXEC, 10);
    close(hello[0]); close(hello[1]); close(ack[0]); close(ack[1]);
    if (writefd < 0 || readfd < 0 || dup2(writefd, 3) < 0 || dup2(readfd, 4) < 0) _exit(77);
    close(writefd); close(readfd);
    /* Every inherited value is discarded; this guard path is fixed and is
     * mounted read-only by the trusted caller after checking its SHA. */
    if (clearenv() || setenv("HOME", "/empty", 1) || setenv("PATH", "/usr/bin", 1) ||
        setenv("LC_ALL", "C", 1) || setenv("GIT_CONFIG_NOSYSTEM", "1", 1) ||
        setenv("GIT_CONFIG_GLOBAL", "/dev/null", 1) || setenv("GIT_OPTIONAL_LOCKS", "0", 1) ||
        setenv("GIT_NO_REPLACE_OBJECTS", "1", 1) || setenv("GIT_TERMINAL_PROMPT", "0", 1) ||
        setenv("LD_PRELOAD", GUARD, 1) || !restrict_exec()) _exit(77);
    execv(GIT, argv);
    _exit(77);
}

static int armed(int fd) {
    struct timespec start, now;
    if (clock_gettime(CLOCK_MONOTONIC, &start) < 0) return 0;
    char token[5]; size_t used = 0;
    while (used < sizeof(token)) {
        if (clock_gettime(CLOCK_MONOTONIC, &now) < 0) return 0;
        long elapsed = (now.tv_sec - start.tv_sec) * 1000 + (now.tv_nsec - start.tv_nsec) / 1000000;
        if (elapsed < 0 || elapsed >= 3000) return 0;
        struct pollfd p = { .fd = fd, .events = POLLIN };
        int rc = poll(&p, 1, (int)(3000 - elapsed));
        if (rc < 0 && errno == EINTR) continue;
        if (rc <= 0) return 0;
        ssize_t got = read(fd, token + used, sizeof(token) - used);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0) return 0;
        used += (size_t)got;
    }
    return !memcmp(token, "TLG1\n", 5);
}

static int readonly(const char *path) {
    struct statvfs st;
    return statvfs(path, &st) == 0 && (st.f_flag & ST_RDONLY);
}

static int guard_shape(void) {
    int fd = open(GUARD, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return 0;
    struct stat st;
    Elf64_Ehdr header;
    int ok = fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_nlink == 1 && !(st.st_mode & 022) &&
        read(fd, &header, sizeof(header)) == sizeof(header) && !memcmp(header.e_ident, ELFMAG, SELFMAG) &&
        header.e_ident[EI_CLASS] == ELFCLASS64 && header.e_ident[EI_DATA] == ELFDATA2LSB &&
        header.e_type == ET_DYN && header.e_machine == EM_X86_64;
    close(fd);
    return ok;
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "--version")) { puts(VERSION); return 0; }
    char *args[32], left[41], right[41];
    if (argc != 4 || !git_args(args, argv[1], argv[2], argv[3], left, right)) return 2;
    char *canonical = realpath(argv[1], NULL);
    int canonical_ok = canonical && !strcmp(canonical, argv[1]);
    free(canonical);
    if (!canonical_ok) { fputs("Linux Git reader source is not canonical.\n", stderr); return 77; }
    if (!readonly(argv[1]) || !readonly(GIT) || !readonly(LOADER) || !readonly(GUARD) || !readonly("/threadlane-git-launcher") || !readonly("/empty")) {
        fputs("Linux Git reader requires sealed read-only mounts.\n", stderr); return 77;
    }
    if (!guard_shape()) { fputs("Linux Git reader guard ELF preflight refused.\n", stderr); return 77; }
    /* Refuse a direct unconfined invocation or an inherited board/credential
     * descriptor. Handshake descriptors are created only after this close. */
    if (syscall(SYS_close_range, 3u, UINT_MAX, 0u) != 0) { fputs("Linux Git reader could not close inherited descriptors.\n", stderr); return 77; }
    int zero = open("/dev/null", O_RDONLY | O_CLOEXEC);
    if (zero < 0 || dup2(zero, 0) < 0) { fputs("Linux Git reader could not null stdin.\n", stderr); return 77; }
    if (zero != 0) close(zero);
    else if (fcntl(0, F_SETFD, 0) < 0) return 77;
    int hello[2], ack[2];
    if (pipe2(hello, O_CLOEXEC) < 0 || pipe2(ack, O_CLOEXEC) < 0) return 77;
    pid_t child = fork();
    if (child < 0) return 77;
    if (!child) child_exec(args, hello, ack);
    close(hello[1]); close(ack[0]);
    /* Supervisor emits proof before allowing Git main to proceed. The outer
     * reader requires this exact stderr handshake and no extra stderr. */
    signal(SIGPIPE, SIG_IGN);
    int ok = armed(hello[0]) && write(2, HANDSHAKE, sizeof(HANDSHAKE)-1) == sizeof(HANDSHAKE)-1 && write(ack[1], "Y", 1) == 1;
    close(hello[0]); close(ack[1]);
    if (!ok) kill(child, SIGKILL); /* only our own unreaped child, never a reused PID */
    int status = 0; pid_t found;
    do { found = waitpid(child, &status, 0); } while (found < 0 && errno == EINTR);
    if (!ok || found != child || !WIFEXITED(status)) { fputs("Linux Git reader guard handshake failed.\n", stderr); return 77; }
    return WEXITSTATUS(status);
}
