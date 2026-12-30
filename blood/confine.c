// What stands between a confined agent and the system on Linux. guard.blood starts this program again as process 1 of
// the agent's own process and network namespace: `threadlane --threadlane-door PORT SOCKET COMMAND...`. It passes
// connections from PORT to the proxy behind SOCKET, starts COMMAND under a filter that refuses Unix sockets, and ends
// with it, which ends everything else in there. An empty SOCKET passes nothing on.
#ifdef __linux__
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <poll.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#if defined(__x86_64__)
#define ARCH AUDIT_ARCH_X86_64
#else
#define ARCH AUDIT_ARCH_AARCH64
#endif
#define LOAD(field) BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, field))
#define IS(value, yes, no) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, value, yes, no)

// A read-only disk does not stop an agent from asking Docker, systemd or tmux to run something outside, and io_uring
// could open such a socket too. One of a pair can send to any socket file unless it is a stream. The kernel's keyring
// comes from the session above. 32-bit and x32 programs count system calls differently, so they get nothing.
static int refuse_sockets(void) {
    struct sock_filter rows[] = {
        LOAD(arch), IS(ARCH, 0, 17),
        LOAD(nr), BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, 0x40000000, 15, 0),
        IS(__NR_io_uring_setup, 14, 0), IS(__NR_keyctl, 13, 0), IS(__NR_add_key, 12, 0), IS(__NR_request_key, 11, 0),
        IS(__NR_socket, 5, 0), IS(__NR_socketpair, 0, 8),
        LOAD(args[1]), BPF_STMT(BPF_ALU | BPF_AND | BPF_K, 15), IS(SOCK_STREAM, 5, 0), IS(SOCK_SEQPACKET, 4, 5),
        LOAD(args[0]), IS(AF_INET, 2, 0), IS(AF_INET6, 1, 0), IS(AF_NETLINK, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | EPERM),
    };
    struct sock_fprog all = { sizeof rows / sizeof *rows, rows };
    return prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) || prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &all);
}

static void pass_on(int in, const char *path) {
    struct sockaddr_un to = { .sun_family = AF_UNIX };
    strncpy(to.sun_path, path, sizeof to.sun_path - 1);
    int out = socket(AF_UNIX, SOCK_STREAM, 0);
    if (out < 0 || connect(out, (struct sockaddr *)&to, sizeof to)) _exit(1);
    struct pollfd ends[2] = { { in, POLLIN, 0 }, { out, POLLIN, 0 } };
    static char buf[65536];
    while (ends[0].fd >= 0 || ends[1].fd >= 0) {
        if (poll(ends, 2, -1) < 0) _exit(1);
        for (int i = 0; i < 2; i++) {
            if (ends[i].fd < 0 || !ends[i].revents) continue;
            int other = i ? in : out;
            ssize_t got = read(ends[i].fd, buf, sizeof buf);
            for (ssize_t at = 0, n; at < got; at += n)
                if ((n = send(other, buf + at, got - at, MSG_NOSIGNAL)) <= 0) _exit(1);
            // One side is done. The other may still have an answer to send.
            if (got <= 0) { shutdown(other, SHUT_WR); ends[i].fd = -1; }
        }
    }
    _exit(0);
}

static void woken(int sig) { (void)sig; }

// Before main, so that the tests' own program does the same as the real one.
__attribute__((constructor)) static void door(int argc, char **argv) {
    if (argc < 5 || strcmp(argv[1], "--threadlane-door") || getpid() != 1) return;
    int allow_unix = 0;
    int arg_off = 0;
    if (argc >= 6 && strcmp(argv[2], "--allow-unix") == 0) {
        allow_unix = 1;
        arg_off = 1;
    }
    const char *port_arg = argv[2 + arg_off];
    const char *sock_arg = argv[3 + arg_off];
    char **cmd_argv = argv + 4 + arg_off;
    // Otherwise the agent could take over this process, which has no filter.
    if (prctl(PR_SET_DUMPABLE, 0, 0, 0, 0)) _exit(126);
    int open = -1;
    if (sock_arg[0]) {
        struct sockaddr_in at = { .sin_family = AF_INET, .sin_port = htons((unsigned short)atoi(port_arg)), .sin_addr = { htonl(INADDR_LOOPBACK) } };
        open = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (open < 0 || bind(open, (struct sockaddr *)&at, sizeof at) || listen(open, 128)) { perror("threadlane door"); _exit(126); }
    }
    // A signal must end the wait in ppoll and not come just before it.
    sigset_t child, before;
    sigemptyset(&child);
    sigaddset(&child, SIGCHLD);
    sigprocmask(SIG_BLOCK, &child, &before);
    struct sigaction act = { .sa_handler = woken };
    sigaction(SIGCHLD, &act, NULL);
    pid_t agent = fork();
    if (agent == 0) {
        sigprocmask(SIG_SETMASK, &before, NULL);
        if (!allow_unix && refuse_sockets()) { perror("threadlane door"); _exit(126); }
        execvp(cmd_argv[0], cmd_argv);
        perror(cmd_argv[0]);
        _exit(127);
    }
    if (agent < 0) _exit(126);
    for (;;) {
        // Process 1 also inherits what the agent's commands leave behind.
        int status;
        for (pid_t gone; (gone = waitpid(-1, &status, WNOHANG)) > 0;)
            if (gone == agent) _exit(WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status));
        struct pollfd wait = { open, POLLIN, 0 };
        if (ppoll(&wait, 1, NULL, &before) <= 0) continue;
        int in = accept4(open, NULL, NULL, SOCK_CLOEXEC);
        if (in < 0) continue;
        if (fork() == 0) { close(open); pass_on(in, sock_arg); }
        close(in);
    }
}
#endif
