/* Source-only Linux publication candidate Git helper. It has no board access
 * or authority. Launch only inside the separately verified candidate namespace:
 * source and helpers read-only, candidate root read-only, only the exact
 * candidate directory writable, no network or arbitrary executable. */
#define _GNU_SOURCE
#include <dirent.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/landlock.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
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
#error "Publication candidate confinement is initially Linux x86-64 only"
#endif

#define GIT "/usr/bin/git"
#define LOADER "/lib64/ld-linux-x86-64.so.2"
#define LOADER_REAL "/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2"
#define BWRAP "/usr/bin/bwrap"
#define GUARD "/threadlane-guard.so"
#define LAUNCHER "/threadlane-candidate-launcher"
#define EMPTY "/empty"
#define VERSION "threadlane-publication-candidate-linux-v1"
#define HANDSHAKE "threadlane-linux-git-guard-v1\n"
#define ROOT_NAME ".threadlane-publication-candidates"
#define BRANCH "threadlane-publication-candidate"

static int safe_part(const char *s) {
    size_t n = strlen(s);
    if (n == 0 || n > 128 || !strcmp(s, ".") || !strcmp(s, "..")) return 0;
    for (size_t i = 0; i < n; ++i) {
        char c = s[i];
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
              (c >= '0' && c <= '9') || c == '.' || c == '_' || c == '-')) return 0;
    }
    return 1;
}

static int hex_oid(const char *s) {
    if (strlen(s) != 40) return 0;
    for (size_t i = 0; i < 40; ++i)
        if (!((s[i] >= '0' && s[i] <= '9') || (s[i] >= 'a' && s[i] <= 'f'))) return 0;
    return 1;
}

static int oid_list(const char *s) {
    if (!*s || strlen(s) > 9 * 41 - 1) return 0;
    int count = 0;
    const char *at = s;
    for (;;) {
        const char *comma = strchr(at, ',');
        size_t n = comma ? (size_t)(comma - at) : strlen(at);
        if (n != 40) return 0;
        for (size_t i = 0; i < n; ++i) {
            char c = at[i];
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return 0;
        }
        if (++count > 9) return 0;
        if (!comma) return 1;
        at = comma + 1;
        if (!*at) return 0;
    }
}

static int under(const char *path, const char *root) {
    size_t n = strlen(root);
    return !strncmp(path, root, n) && (path[n] == '/' || path[n] == 0);
}

static int safe_repo_path(const char *path) {
    size_t n = strlen(path);
    if (n == 0 || n > 1024 || path[0] == '/' || path[n - 1] == '/') return 0;
    const char *at = path;
    while (*at) {
        const char *slash = strchr(at, '/');
        size_t len = slash ? (size_t)(slash - at) : strlen(at);
        if (len >= 129) return 0;
        char part[130];
        memcpy(part, at, len); part[len] = 0;
        if (!safe_part(part)) return 0;
        if (!slash) return 1;
        at = slash + 1;
        if (!*at) return 0;
    }
    return 0;
}

static int split_oid(const char *raw, char *copy, size_t cap, char **out, int want) {
    size_t len = strlen(raw);
    if (len == 0 || len >= cap) return 0;
    memcpy(copy, raw, len + 1);
    int count = 0;
    char *at = copy;
    while (count < want) {
        out[count++] = at;
        char *colon = strchr(at, ':');
        if (count == want) {
            if (colon) return 0;
        } else {
            if (!colon) return 0;
            *colon = 0;
            at = colon + 1;
        }
    }
    for (int i = 0; i < want; ++i)
        if (!hex_oid(out[i])) return 0;
    return 1;
}

/* No option, shell, subcommand, hook, filter, transport, network or revision
 * can pass through unchecked. Only these fixed candidate operations exist. */
static int git_args(char **out, const char *candidate, const char *kind, const char *oid) {
    static char oid_copy[2048];
    static char verify_ids[10][41];
    char *parts[3];
    int n = 0;
#define PUSH(s) out[n++] = (char *)(s)
    PUSH(GIT); PUSH("-C"); PUSH(candidate);
    PUSH("-c"); PUSH("core.hooksPath=/dev/null");
    PUSH("-c"); PUSH("core.fsmonitor=false");
    PUSH("-c"); PUSH("core.attributesFile=/dev/null");
    PUSH("-c"); PUSH("core.excludesFile=/dev/null");
    PUSH("-c"); PUSH("submodule.recurse=false");
    PUSH("-c"); PUSH("core.commitGraph=false");
    PUSH("-c"); PUSH("core.multiPackIndex=false");
    PUSH("-c"); PUSH("protocol.allow=never");
    PUSH("-c"); PUSH("commit.gpgsign=false");
    PUSH("-c"); PUSH("tag.gpgsign=false");
    PUSH("-c"); PUSH("merge.verifySignatures=false");
    PUSH("-c"); PUSH("rerere.enabled=false");
    PUSH("-c"); PUSH("rerere.autoupdate=false");
    PUSH("-c"); PUSH("merge.renormalize=false");
    PUSH("-c"); PUSH("core.autocrlf=false");
    PUSH("-c"); PUSH("core.safecrlf=false");
    PUSH("-c"); PUSH("maintenance.auto=false");
    PUSH("-c"); PUSH("gc.auto=0");
    PUSH("-c"); PUSH("user.name=Threadlane");
    PUSH("-c"); PUSH("user.email=threadlane@localhost");
    if (!strcmp(kind, "init") && !*oid) {
        PUSH("init"); PUSH("--quiet"); PUSH("--template=" EMPTY); PUSH("--initial-branch=unborn");
    } else if (!strcmp(kind, "config") && !*oid) {
        PUSH("config"); PUSH("--local"); PUSH("--no-includes"); PUSH("--null"); PUSH("--list");
    } else if (!strcmp(kind, "verify") && oid_list(oid)) {
        PUSH("fsck"); PUSH("--strict"); PUSH("--no-reflogs"); PUSH("--no-dangling");
        int count = 0;
        const char *at = oid;
        for (;;) {
            const char *comma = strchr(at, ',');
            size_t len = comma ? (size_t)(comma - at) : strlen(at);
            if (count >= 9 || len != 40) return 0;
            memcpy(verify_ids[count], at, 40); verify_ids[count][40] = 0;
            PUSH(verify_ids[count++]);
            if (!comma) break;
            at = comma + 1;
        }
    } else if (!strcmp(kind, "checkout") && hex_oid(oid)) {
        PUSH("checkout"); PUSH("--quiet"); PUSH("-b"); PUSH(BRANCH); PUSH(oid);
    } else if (!strcmp(kind, "head") && !*oid) {
        PUSH("rev-parse"); PUSH("--verify"); PUSH("HEAD");
    } else if (!strcmp(kind, "branch") && !*oid) {
        PUSH("symbolic-ref"); PUSH("--quiet"); PUSH("HEAD");
    } else if (!strcmp(kind, "tree") && !*oid) {
        PUSH("rev-parse"); PUSH("--verify"); PUSH("HEAD^{tree}");
    } else if (!strcmp(kind, "contains") && hex_oid(oid)) {
        PUSH("merge-base"); PUSH("--is-ancestor"); PUSH(oid); PUSH("HEAD");
    } else if (!strcmp(kind, "conflicts") && !*oid) {
        PUSH("diff"); PUSH("--no-ext-diff"); PUSH("--no-textconv"); PUSH("--name-only");
        PUSH("--diff-filter=U"); PUSH("-z"); PUSH("--");
    } else if (!strcmp(kind, "mergehead") && !*oid) {
        PUSH("rev-parse"); PUSH("--verify"); PUSH("MERGE_HEAD");
    } else if (!strcmp(kind, "parents") && !*oid) {
        PUSH("rev-list"); PUSH("--parents"); PUSH("-n"); PUSH("1"); PUSH("HEAD");
    } else if (!strcmp(kind, "treeof") && hex_oid(oid)) {
        snprintf(oid_copy, sizeof(oid_copy), "%s^{tree}", oid);
        PUSH("rev-parse"); PUSH("--verify"); PUSH(oid_copy);
    } else if (!strcmp(kind, "ancestor") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 2)) {
        PUSH("merge-base"); PUSH("--is-ancestor"); PUSH(parts[0]); PUSH(parts[1]);
    } else if (!strcmp(kind, "base") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 2)) {
        PUSH("merge-base"); PUSH("--all"); PUSH(parts[0]); PUSH(parts[1]);
    } else if (!strcmp(kind, "merge-tree") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 2)) {
        PUSH("merge-tree"); PUSH("--write-tree"); PUSH("--no-messages"); PUSH("--name-only");
        PUSH("-z"); PUSH(parts[0]); PUSH(parts[1]);
    } else if (!strcmp(kind, "read-merge") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 3)) {
        PUSH("read-tree"); PUSH("-m"); PUSH("-u"); PUSH(parts[0]); PUSH(parts[1]); PUSH(parts[2]);
    } else if (!strcmp(kind, "load-tree") && hex_oid(oid)) {
        PUSH("read-tree"); PUSH("--reset"); PUSH("-u"); PUSH(oid);
    } else if (!strcmp(kind, "commit") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 3)) {
        PUSH("commit-tree"); PUSH(parts[0]); PUSH("-p"); PUSH(parts[1]); PUSH("-p"); PUSH(parts[2]);
        PUSH("-m"); PUSH("Merge publication target into task branch");
    } else if (!strcmp(kind, "advance") && split_oid(oid, oid_copy, sizeof(oid_copy), parts, 2)) {
        PUSH("update-ref"); PUSH("-m"); PUSH("threadlane publication candidate");
        PUSH("HEAD"); PUSH(parts[0]); PUSH(parts[1]);
    } else if (!strcmp(kind, "entry")) {
        size_t len = strlen(oid);
        if (len < 42 || oid[40] != ':') return 0;
        memcpy(oid_copy, oid, 40);
        oid_copy[40] = 0;
        if (!hex_oid(oid_copy)) return 0;
        const char *path = oid + 41;
        if (!safe_repo_path(path)) return 0;
        PUSH("ls-tree"); PUSH("-z"); PUSH(oid_copy); PUSH("--"); PUSH(path);
    } else if (!strcmp(kind, "blob") && hex_oid(oid)) {
        PUSH("cat-file"); PUSH("blob"); PUSH(oid);
    } else {
        return 0;
    }
    out[n] = NULL;
    return n < 64;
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
     * guard is mandatory because a loader alone could execute repository ELF data. */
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
    if (clearenv() || setenv("HOME", EMPTY, 1) || setenv("PATH", "/usr/bin", 1) ||
        setenv("LC_ALL", "C", 1) || setenv("TZ", "UTC", 1) ||
        setenv("GIT_CONFIG_NOSYSTEM", "1", 1) || setenv("GIT_CONFIG_GLOBAL", "/dev/null", 1) ||
        setenv("GIT_ATTR_NOSYSTEM", "1", 1) || setenv("GIT_OPTIONAL_LOCKS", "0", 1) ||
        setenv("GIT_NO_REPLACE_OBJECTS", "1", 1) || setenv("GIT_NO_LAZY_FETCH", "1", 1) ||
        setenv("GIT_TERMINAL_PROMPT", "0", 1) || setenv("LD_PRELOAD", GUARD, 1) ||
        !restrict_exec()) _exit(77);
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

static int canonical_dir(const char *path) {
    if (path[0] != '/' || !strcmp(path, "/") || strpbrk(path, "\r\n")) return 0;
    char *canonical = realpath(path, NULL);
    if (!canonical) return 0;
    int ok = !strcmp(canonical, path);
    free(canonical);
    if (!ok) return 0;
    struct stat st;
    return lstat(path, &st) == 0 && S_ISDIR(st.st_mode) && st.st_uid == geteuid();
}

static int private_dir(const char *path) {
    struct stat st;
    return canonical_dir(path) && lstat(path, &st) == 0 && (st.st_mode & 077) == 0;
}

static int guard_shape(void) {
    int fd = open(GUARD, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return 0;
    struct stat st;
    Elf64_Ehdr header;
    int ok = fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_nlink == 1 && !(st.st_mode & 022) &&
        read(fd, &header, sizeof(header)) == (ssize_t)sizeof(header) && !memcmp(header.e_ident, ELFMAG, SELFMAG) &&
        header.e_ident[EI_CLASS] == ELFCLASS64 && header.e_ident[EI_DATA] == ELFDATA2LSB &&
        header.e_type == ET_DYN && header.e_machine == EM_X86_64;
    close(fd);
    return ok;
}

static int candidate_empty(const char *candidate) {
    DIR *dir = opendir(candidate);
    if (!dir) return 0;
    struct dirent *item;
    int empty = 1;
    while ((item = readdir(dir)) != NULL) {
        if (!strcmp(item->d_name, ".") || !strcmp(item->d_name, "..")) continue;
        empty = 0;
        break;
    }
    closedir(dir);
    return empty;
}

static int candidate_git_dir(const char *candidate) {
    char path[PATH_MAX];
    if (snprintf(path, sizeof(path), "%s/.git", candidate) >= (int)sizeof(path)) return 0;
    char *canonical = realpath(path, NULL);
    if (!canonical) return 0;
    int ok = !strcmp(canonical, path);
    free(canonical);
    if (!ok) return 0;
    struct stat st;
    return lstat(path, &st) == 0 && S_ISDIR(st.st_mode) && st.st_uid == geteuid() && (st.st_mode & 077) == 0;
}

static char *trim(char *s) {
    while (*s == ' ' || *s == '\t') ++s;
    size_t n = strlen(s);
    while (n && (s[n - 1] == ' ' || s[n - 1] == '\t' || s[n - 1] == '\r')) s[--n] = 0;
    return s;
}

/* A candidate config is created only by fixed init and never copied from the
 * source. Refuse every extra key, include, hook, filter, merge driver, helper,
 * protocol, remote or alias even when the helper is invoked directly. */
static int candidate_config_ok(const char *candidate) {
    char path[PATH_MAX];
    if (snprintf(path, sizeof(path), "%s/.git/config", candidate) >= (int)sizeof(path)) return 0;
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return 0;
    struct stat st;
    char text[4097];
    ssize_t got = -1;
    if (fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_nlink == 1 && st.st_uid == geteuid() &&
        !(st.st_mode & 022) && st.st_size > 0 && st.st_size < (off_t)sizeof(text)) {
        got = read(fd, text, sizeof(text) - 1);
    }
    close(fd);
    if (got <= 0 || got != st.st_size) return 0;
    text[got] = 0;
    if (strchr(text, '\0') != text + got) return 0;
    int in_core = 0, core_once = 0;
    unsigned seen = 0;
    char *at = text;
    while (*at) {
        char *end = strchr(at, '\n');
        if (end) *end = 0;
        char *line = trim(at);
        if (*line) {
            if (line[0] == '[') {
                if (strcmp(line, "[core]") || core_once++) return 0;
                in_core = 1;
            } else {
                if (!in_core) return 0;
                char *eq = strchr(line, '=');
                if (!eq) return 0;
                *eq = 0;
                char *key = trim(line), *value = trim(eq + 1);
                unsigned bit = 0;
                if (!strcmp(key, "repositoryformatversion")) {
                    if (strcmp(value, "0")) return 0;
                    bit = 1u;
                } else if (!strcmp(key, "bare")) {
                    if (strcmp(value, "false")) return 0;
                    bit = 2u;
                } else if (!strcmp(key, "filemode")) {
                    if (strcmp(value, "true") && strcmp(value, "false")) return 0;
                    bit = 4u;
                } else if (!strcmp(key, "logallrefupdates")) {
                    if (strcmp(value, "true") && strcmp(value, "false")) return 0;
                    bit = 8u;
                } else if (!strcmp(key, "ignorecase") || !strcmp(key, "precomposeunicode") ||
                           !strcmp(key, "symlinks")) {
                    if (strcmp(value, "true") && strcmp(value, "false")) return 0;
                    bit = 16u;
                } else return 0;
                if (seen & bit) return 0;
                seen |= bit;
            }
        }
        if (!end) break;
        at = end + 1;
    }
    return seen == (1u | 2u | 4u | 8u);
}

/* Small self-contained SHA-256 used only to bind actual opened tool bytes to
 * the installed profile pins. The host-side mode below never hashes a path
 * separately from the descriptor it later binds. */
typedef struct {
    uint32_t h[8];
    uint64_t bits;
    unsigned char buf[64];
    size_t used;
} sha256_ctx;

static const uint32_t sha256_k[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u
};

static uint32_t rotr32(uint32_t x, int n) {
    return (x >> n) | (x << (32 - n));
}

static void sha256_block(sha256_ctx *ctx, const unsigned char block[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; ++i) {
        w[i] = ((uint32_t)block[i * 4] << 24) | ((uint32_t)block[i * 4 + 1] << 16) |
               ((uint32_t)block[i * 4 + 2] << 8) | (uint32_t)block[i * 4 + 3];
    }
    for (int i = 16; i < 64; ++i) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->h[0], b = ctx->h[1], c = ctx->h[2], d = ctx->h[3];
    uint32_t e = ctx->h[4], f = ctx->h[5], g = ctx->h[6], h = ctx->h[7];
    for (int i = 0; i < 64; ++i) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + s1 + ch + sha256_k[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = s0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    ctx->h[0] += a; ctx->h[1] += b; ctx->h[2] += c; ctx->h[3] += d;
    ctx->h[4] += e; ctx->h[5] += f; ctx->h[6] += g; ctx->h[7] += h;
}

static void sha256_init(sha256_ctx *ctx) {
    ctx->h[0] = 0x6a09e667u; ctx->h[1] = 0xbb67ae85u; ctx->h[2] = 0x3c6ef372u; ctx->h[3] = 0xa54ff53au;
    ctx->h[4] = 0x510e527fu; ctx->h[5] = 0x9b05688cu; ctx->h[6] = 0x1f83d9abu; ctx->h[7] = 0x5be0cd19u;
    ctx->bits = 0; ctx->used = 0;
}

static void sha256_update(sha256_ctx *ctx, const unsigned char *data, size_t len) {
    ctx->bits += (uint64_t)len * 8u;
    while (len > 0) {
        size_t take = 64 - ctx->used;
        if (take > len) take = len;
        memcpy(ctx->buf + ctx->used, data, take);
        ctx->used += take;
        data += take;
        len -= take;
        if (ctx->used == 64) {
            sha256_block(ctx, ctx->buf);
            ctx->used = 0;
        }
    }
}

static void sha256_final(sha256_ctx *ctx, unsigned char out[32]) {
    uint64_t bits = ctx->bits;
    unsigned char pad[72];
    memset(pad, 0, sizeof(pad));
    pad[0] = 0x80;
    size_t padlen = (ctx->used < 56) ? (56 - ctx->used) : (120 - ctx->used);
    sha256_update(ctx, pad, padlen);
    for (int i = 0; i < 8; ++i) {
        ctx->buf[ctx->used + i] = (unsigned char)(bits >> (56 - i * 8));
    }
    ctx->used += 8;
    sha256_block(ctx, ctx->buf);
    ctx->used = 0;
    for (int i = 0; i < 8; ++i) {
        out[i * 4] = (unsigned char)(ctx->h[i] >> 24);
        out[i * 4 + 1] = (unsigned char)(ctx->h[i] >> 16);
        out[i * 4 + 2] = (unsigned char)(ctx->h[i] >> 8);
        out[i * 4 + 3] = (unsigned char)ctx->h[i];
    }
}

static int sha256_fd(int fd, const char *expected) {
    struct stat before;
    if (fstat(fd, &before) < 0) return 0;
    if (!S_ISREG(before.st_mode) || before.st_size <= 0 || before.st_size > 67108864 ||
        (before.st_mode & 022) != 0) return 0;
    if (strlen(expected) != 64) return 0;
    for (int i = 0; i < 64; ++i) {
        char c = expected[i];
        if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return 0;
    }
    sha256_ctx ctx;
    sha256_init(&ctx);
    uint64_t at = 0, size = (uint64_t)before.st_size;
    unsigned char chunk[65536];
    while (at < size) {
        size_t want = size - at > sizeof(chunk) ? sizeof(chunk) : (size_t)(size - at);
        ssize_t got = pread(fd, chunk, want, (off_t)at);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0 || (size_t)got > want) return 0;
        sha256_update(&ctx, chunk, (size_t)got);
        at += (uint64_t)got;
    }
    unsigned char digest[32];
    sha256_final(&ctx, digest);
    char hex[65];
    static const char *digits = "0123456789abcdef";
    for (int i = 0; i < 32; ++i) {
        hex[i * 2] = digits[digest[i] >> 4];
        hex[i * 2 + 1] = digits[digest[i] & 15];
    }
    hex[64] = 0;
    struct stat after;
    if (fstat(fd, &after) < 0) return 0;
    if (after.st_dev != before.st_dev || after.st_ino != before.st_ino ||
        after.st_size != before.st_size || after.st_mode != before.st_mode ||
        after.st_nlink != before.st_nlink) return 0;
    return !memcmp(hex, expected, 65);
}

static int canonical_file_path(const char *path) {
    if (!path || path[0] != '/' || strpbrk(path, "\r\n")) return 0;
    char *canonical = realpath(path, NULL);
    if (!canonical) return 0;
    int ok = !strcmp(canonical, path);
    free(canonical);
    return ok;
}

static int open_regular_nofollow(const char *path, int private_owner) {
    if (!canonical_file_path(path)) return -1;
    int fd = open(path, O_RDONLY | O_NOFOLLOW);
    if (fd < 0) return -1;
    struct stat st;
    if (fstat(fd, &st) < 0 || !S_ISREG(st.st_mode) || (st.st_mode & 022) != 0 ||
        (private_owner && (st.st_uid != geteuid() || st.st_nlink != 1))) {
        close(fd);
        return -1;
    }
    struct stat again;
    if (lstat(path, &again) < 0 || !S_ISREG(again.st_mode) ||
        again.st_dev != st.st_dev || again.st_ino != st.st_ino) {
        close(fd);
        return -1;
    }
    return fd;
}

static int open_system_tool(const char *path, const char *expected) {
    int fd = open_regular_nofollow(path, 0);
    if (fd < 0 || !sha256_fd(fd, expected)) {
        if (fd >= 0) close(fd);
        return -1;
    }
    return fd;
}

static int base_name_is(const char *path, const char *name) {
    const char *slash = strrchr(path, '/');
    return slash && !strcmp(slash + 1, name);
}

/* Disposable fixture-only host invocation. It hashes opened descriptors and
 * binds those exact files into bubblewrap, but it is still reached through a
 * mutable outer launcher path and mounts directories by canonical path.
 * Production publication candidate invocation remains inactive/unavailable in
 * Blood until a write-sealed helper snapshot executable and opened directory
 * identities can be passed through the exec ABI. Do not relax the sandbox or
 * treat this fixture mode as immutable production invocation authority. */
static int host_sandbox(int argc, char **argv) {
    if (argc != 14) return 2;
    const char *launcher_sha = argv[2], *guard_path = argv[3], *guard_sha = argv[4];
    const char *git_sha = argv[5], *loader_sha = argv[6], *bwrap_sha = argv[7];
    const char *source = argv[8], *candidate = argv[9], *parent = argv[10], *empty = argv[11];
    const char *kind = argv[12], *oid = argv[13];
    char *probe[64];
    if (!git_args(probe, candidate, kind, oid)) {
        fputs("Publication candidate sealed invocation operation refused.\n", stderr);
        return 2;
    }
    if (!canonical_dir(source) || !canonical_dir(candidate) || !canonical_dir(parent) || !canonical_dir(empty) ||
        !private_dir(candidate) || !private_dir(parent) || !private_dir(empty)) {
        fputs("Publication candidate sealed invocation paths refused.\n", stderr);
        return 77;
    }
    if (strncmp(source, "/home/", 6) || strncmp(candidate, "/home/", 6) ||
        strncmp(parent, "/home/", 6) || strncmp(empty, "/home/", 6)) {
        fputs("Publication candidate sealed invocation requires canonical /home paths.\n", stderr);
        return 77;
    }
    const char *slash = strrchr(candidate, '/');
    if (!slash || slash == candidate) return 77;
    char parent_expected[PATH_MAX];
    size_t parent_len = (size_t)(slash - candidate);
    if (parent_len == 0 || parent_len + 1 >= sizeof(parent_expected)) return 77;
    memcpy(parent_expected, candidate, parent_len);
    parent_expected[parent_len] = 0;
    const char *leaf = slash + 1;
    if (!safe_part(leaf) || strcmp(parent_expected, parent) || under(candidate, source) || under(source, candidate) ||
        under(parent, source) || under(source, parent) || under(empty, source) || under(source, empty) ||
        under(parent, empty) || under(empty, parent)) {
        fputs("Publication candidate sealed invocation allocation shape refused.\n", stderr);
        return 77;
    }
    const char *root_part = strrchr(parent, '/');
    if (!root_part || strcmp(root_part + 1, ROOT_NAME)) {
        fputs("Publication candidate sealed invocation is outside its private root.\n", stderr);
        return 77;
    }
    if (!base_name_is(guard_path, "threadlane-guard.so")) {
        fputs("Publication candidate guard path refused.\n", stderr);
        return 77;
    }
    int self_fd = open("/proc/self/exe", O_RDONLY);
    if (self_fd < 0 || !sha256_fd(self_fd, launcher_sha)) {
        fputs("Publication candidate executing launcher identity mismatch.\n", stderr);
        if (self_fd >= 0) close(self_fd);
        return 77;
    }
    int guard_fd = open_regular_nofollow(guard_path, 1);
    if (guard_fd < 0 || !sha256_fd(guard_fd, guard_sha)) {
        fputs("Publication candidate guard identity mismatch.\n", stderr);
        if (guard_fd >= 0) close(guard_fd);
        close(self_fd);
        return 77;
    }
    int git_fd = open_system_tool(GIT, git_sha);
    int loader_fd = open_system_tool(LOADER_REAL, loader_sha);
    int bwrap_fd = open_system_tool(BWRAP, bwrap_sha);
    if (git_fd < 0 || loader_fd < 0 || bwrap_fd < 0) {
        fputs("Publication candidate system tool identity mismatch.\n", stderr);
        if (git_fd >= 0) close(git_fd);
        if (loader_fd >= 0) close(loader_fd);
        if (bwrap_fd >= 0) close(bwrap_fd);
        if (guard_fd >= 0) close(guard_fd);
        close(self_fd);
        return 77;
    }
    if (fcntl(bwrap_fd, F_SETFD, FD_CLOEXEC) < 0) return 77;
    char self_s[16], guard_s[16], git_s[16], loader_s[16];
    snprintf(self_s, sizeof(self_s), "%d", self_fd);
    snprintf(guard_s, sizeof(guard_s), "%d", guard_fd);
    snprintf(git_s, sizeof(git_s), "%d", git_fd);
    snprintf(loader_s, sizeof(loader_s), "%d", loader_fd);
    char *args[96];
    int n = 0;
#define PUSH_ARG(s) do { if (n >= 95) return 77; args[n++] = (char *)(s); } while (0)
    PUSH_ARG("bwrap");
    PUSH_ARG("--unshare-user"); PUSH_ARG("--unshare-pid"); PUSH_ARG("--unshare-ipc"); PUSH_ARG("--unshare-net");
    PUSH_ARG("--disable-userns"); PUSH_ARG("--assert-userns-disabled"); PUSH_ARG("--as-pid-1"); PUSH_ARG("--new-session");
    PUSH_ARG("--die-with-parent"); PUSH_ARG("--cap-drop"); PUSH_ARG("ALL");
    PUSH_ARG("--tmpfs"); PUSH_ARG("/");
    PUSH_ARG("--dir"); PUSH_ARG("/usr"); PUSH_ARG("--dir"); PUSH_ARG("/usr/bin"); PUSH_ARG("--dir"); PUSH_ARG("/etc");
    PUSH_ARG("--ro-bind"); PUSH_ARG("/usr/lib"); PUSH_ARG("/usr/lib");
    PUSH_ARG("--ro-bind"); PUSH_ARG("/usr/lib64"); PUSH_ARG("/usr/lib64");
    PUSH_ARG("--symlink"); PUSH_ARG("usr/lib"); PUSH_ARG("/lib");
    PUSH_ARG("--symlink"); PUSH_ARG("usr/lib64"); PUSH_ARG("/lib64");
    PUSH_ARG("--ro-bind-fd"); PUSH_ARG(git_s); PUSH_ARG(GIT);
    PUSH_ARG("--ro-bind-fd"); PUSH_ARG(loader_s); PUSH_ARG(LOADER_REAL);
    PUSH_ARG("--ro-bind"); PUSH_ARG("/etc/ld.so.cache"); PUSH_ARG("/etc/ld.so.cache");
    PUSH_ARG("--dev"); PUSH_ARG("/dev"); PUSH_ARG("--remount-ro"); PUSH_ARG("/dev");
    PUSH_ARG("--proc"); PUSH_ARG("/proc");
    PUSH_ARG("--tmpfs"); PUSH_ARG("/tmp"); PUSH_ARG("--remount-ro"); PUSH_ARG("/tmp");
    PUSH_ARG("--ro-bind"); PUSH_ARG(source); PUSH_ARG(source);
    PUSH_ARG("--ro-bind"); PUSH_ARG(empty); PUSH_ARG(EMPTY);
    PUSH_ARG("--ro-bind"); PUSH_ARG(parent); PUSH_ARG(parent);
    PUSH_ARG("--bind"); PUSH_ARG(candidate); PUSH_ARG(candidate);
    PUSH_ARG("--ro-bind-fd"); PUSH_ARG(self_s); PUSH_ARG(LAUNCHER);
    PUSH_ARG("--ro-bind-fd"); PUSH_ARG(guard_s); PUSH_ARG(GUARD);
    PUSH_ARG("--remount-ro"); PUSH_ARG("/");
    PUSH_ARG("--clearenv");
    PUSH_ARG("--chdir"); PUSH_ARG("/");
    PUSH_ARG(LAUNCHER); PUSH_ARG(source); PUSH_ARG(candidate); PUSH_ARG(kind); PUSH_ARG(oid);
    args[n] = NULL;
#undef PUSH_ARG
    char *envp[] = { NULL };
    syscall(SYS_execveat, bwrap_fd, "", args, envp, AT_EMPTY_PATH);
    fputs("Publication candidate sealed helper could not start its sandbox.\n", stderr);
    return 77;
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "--version")) { puts(VERSION); return 0; }
    if (argc >= 2 && !strcmp(argv[1], "--sandbox")) return host_sandbox(argc, argv);
    char *args[64];
    if (argc != 5 || !git_args(args, argv[2], argv[3], argv[4])) return 2;
    const char *source = argv[1], *candidate = argv[2], *kind = argv[3];
    if (!canonical_dir(source) || !canonical_dir(candidate) || !private_dir(candidate)) {
        fputs("Publication candidate paths are not canonical private directories.\n", stderr); return 77;
    }
    if (!strncmp(source, "/home/", 6) && !strncmp(candidate, "/home/", 6)) {}
    else { fputs("Publication candidate requires canonical /home paths.\n", stderr); return 77; }
    if (under(candidate, source) || under(source, candidate)) {
        fputs("Publication candidate overlaps its source.\n", stderr); return 77;
    }
    char parent[PATH_MAX];
    if (snprintf(parent, sizeof(parent), "%s", candidate) >= (int)sizeof(parent)) return 77;
    char *slash = strrchr(parent, '/');
    if (!slash || slash == parent) return 77;
    *slash = 0;
    const char *leaf = slash + 1;
    if (!safe_part(leaf) || !private_dir(parent)) {
        fputs("Publication candidate allocation shape refused.\n", stderr); return 77;
    }
    char *root_base = strrchr(parent, '/');
    if (!root_base || strcmp(root_base + 1, ROOT_NAME)) {
        fputs("Publication candidate is outside its private root.\n", stderr); return 77;
    }
    if (!readonly(source) || !readonly(parent) || readonly(candidate)) {
        fputs("Publication candidate requires one writable candidate under read-only roots.\n", stderr); return 77;
    }
    if (!readonly(GIT) || !readonly(LOADER) || !readonly(GUARD) || !readonly(LAUNCHER) ||
        !readonly("/usr/lib") || !readonly("/usr/lib64") || !readonly("/etc/ld.so.cache") ||
        !readonly(EMPTY) || !readonly("/") || !readonly("/tmp") || !readonly("/dev")) {
        fputs("Publication candidate requires sealed read-only tools and namespace.\n", stderr); return 77;
    }
    if (!guard_shape()) { fputs("Publication candidate guard ELF preflight refused.\n", stderr); return 77; }
    if (!strcmp(kind, "init")) {
        if (!candidate_empty(candidate)) { fputs("Publication candidate folder is not empty.\n", stderr); return 77; }
    } else if (!candidate_git_dir(candidate) || !candidate_config_ok(candidate)) {
        fputs("Publication candidate Git administration or config refused.\n", stderr); return 77;
    }
    if (syscall(SYS_close_range, 3u, UINT_MAX, 0u) != 0) {
        fputs("Publication candidate could not close inherited descriptors.\n", stderr); return 77;
    }
    int zero = open("/dev/null", O_RDONLY | O_CLOEXEC);
    if (zero < 0 || dup2(zero, 0) < 0) { fputs("Publication candidate could not null stdin.\n", stderr); return 77; }
    if (zero != 0) close(zero);
    else if (fcntl(0, F_SETFD, 0) < 0) return 77;
    umask(077);
    int hello[2], ack[2];
    if (pipe2(hello, O_CLOEXEC) < 0 || pipe2(ack, O_CLOEXEC) < 0) return 77;
    pid_t child = fork();
    if (child < 0) return 77;
    if (!child) child_exec(args, hello, ack);
    close(hello[1]); close(ack[0]);
    signal(SIGPIPE, SIG_IGN);
    int ok = armed(hello[0]) && write(2, HANDSHAKE, sizeof(HANDSHAKE) - 1) == sizeof(HANDSHAKE) - 1 &&
        write(ack[1], "Y", 1) == 1;
    close(hello[0]); close(ack[1]);
    if (!ok) kill(child, SIGKILL);
    int status = 0; pid_t found;
    do { found = waitpid(child, &status, 0); } while (found < 0 && errno == EINTR);
    if (!ok || found != child || !WIFEXITED(status)) {
        fputs("Publication candidate guard handshake failed.\n", stderr); return 77;
    }
    return WEXITSTATUS(status);
}
