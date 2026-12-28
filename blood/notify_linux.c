// Notifications on Linux, through the service of the desktop (org.freedesktop.Notifications).
// alerts.blood decides what a notification says and which buttons it gets.
// libsystemd is loaded only here, so the program also starts where it is missing. Then there are no notifications.
#include <dirent.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

typedef struct sd_bus sd_bus;
typedef struct sd_bus_message sd_bus_message;
typedef struct { const char *name, *message; int need_free; } sd_bus_error;
typedef int (*handler)(sd_bus_message *, void *, sd_bus_error *);

static struct {
    int (*open_user)(sd_bus **);
    int (*set_method_call_timeout)(sd_bus *, uint64_t);
    int (*get_bus_id)(sd_bus *, uint8_t[16]);
    int (*match_signal)(sd_bus *, void **, const char *, const char *, const char *, const char *, handler, void *);
    int (*process)(sd_bus *, sd_bus_message **);
    int (*call)(sd_bus *, sd_bus_message *, uint64_t, sd_bus_error *, sd_bus_message **);
    int (*call_method)(sd_bus *, const char *, const char *, const char *, const char *, sd_bus_error *, sd_bus_message **, const char *, ...);
    int (*message_new_method_call)(sd_bus *, sd_bus_message **, const char *, const char *, const char *, const char *);
    int (*message_append)(sd_bus_message *, const char *, ...);
    int (*message_append_strv)(sd_bus_message *, char **);
    int (*message_read)(sd_bus_message *, const char *, ...);
    int (*message_read_strv)(sd_bus_message *, char ***);
    const char *(*message_get_sender)(sd_bus_message *);
    sd_bus_message *(*message_unref)(sd_bus_message *);
    sd_bus *(*flush_close_unref)(sd_bus *);
} sd;

#define SERVICE "org.freedesktop.Notifications"
#define OBJECT "/org/freedesktop/Notifications"

static sd_bus *bus;
static char bus_id[33];
static time_t tried;
// Which notifications this process answers for: those in `shown` whose identifier starts with `space`.
static char shown[4096], space[256];
static char *presses[32];
static unsigned waiting;

static char *text(const uint8_t *at, uint64_t len) {
    char *out = malloc(len + 1);
    if (!out) abort();
    memcpy(out, at, len);
    out[len] = 0;
    return out;
}

// `shown` has a file for each notification on the screen, named by the number the desktop gave it. The window and the hubs
// share them, because one can show what another has to withdraw or answer. A number means something only to the service
// that gave it, so the file also says which one that was.
static int recall(const char *name, char owner[128], char id[4096]) {
    char path[4400];
    snprintf(path, sizeof path, "%s/%s", shown, name);
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    char bus_was[64] = "";
    int ok = fscanf(f, "%63s %127s\n", bus_was, owner) == 2 && fgets(id, 4096, f);
    fclose(f);
    // Left from an earlier login.
    if (!ok || strcmp(bus_was, bus_id)) { unlink(path); return 0; }
    return !strncmp(id, space, strlen(space));
}

static void forget(const char *name) {
    char path[4400];
    snprintf(path, sizeof path, "%s/%s", shown, name);
    unlink(path);
}

static void pressed(sd_bus_message *m, uint32_t number, const char *act, const char *said) {
    char name[16], owner[128], id[4096], row[16384];
    snprintf(name, sizeof name, "%u", number);
    const char *from = sd.message_get_sender(m);
    if (!from || !recall(name, owner, id) || strcmp(owner, from)) return;
    forget(name);
    int n = snprintf(row, sizeof row, "%s\n%s\n%s", id, act, said);
    if (n > 0 && (size_t)n < sizeof row && waiting < 32) presses[waiting++] = strdup(row);
}

static int on_action(sd_bus_message *m, void *u, sd_bus_error *e) {
    (void)u; (void)e;
    uint32_t number;
    const char *act;
    if (sd.message_read(m, "us", &number, &act) > 0) pressed(m, number, strcmp(act, "default") ? act : "", "");
    return 0;
}

static int on_reply(sd_bus_message *m, void *u, sd_bus_error *e) {
    (void)u; (void)e;
    uint32_t number;
    const char *said;
    if (sd.message_read(m, "us", &number, &said) > 0) pressed(m, number, "reply", said);
    return 0;
}

static int on_closed(sd_bus_message *m, void *u, sd_bus_error *e) {
    (void)u; (void)e;
    uint32_t number, why;
    char name[16], owner[128], id[4096];
    const char *from = sd.message_get_sender(m);
    // 1 is a banner that timed out. Some desktops keep it in a list, where it can still be pressed.
    if (sd.message_read(m, "uu", &number, &why) <= 0 || why == 1) return 0;
    snprintf(name, sizeof name, "%u", number);
    if (from && recall(name, owner, id) && !strcmp(owner, from)) forget(name);
    return 0;
}

static int load(void) {
    static int state;
    if (state) return state > 0;
    state = -1;
    void *lib = dlopen("libsystemd.so.0", RTLD_NOW | RTLD_LOCAL);
    if (!lib) lib = dlopen("libelogind.so.0", RTLD_NOW | RTLD_LOCAL);
    if (!lib) return 0;
#define NEED(f) if (!(*(void **)&sd.f = dlsym(lib, "sd_bus_" #f))) return 0
    NEED(open_user); NEED(set_method_call_timeout); NEED(get_bus_id); NEED(match_signal); NEED(process); NEED(call); NEED(call_method);
    NEED(message_new_method_call); NEED(message_append); NEED(message_append_strv); NEED(message_read); NEED(message_read_strv);
    NEED(message_get_sender); NEED(message_unref); NEED(flush_close_unref);
    state = 1;
    return 1;
}

static void hang_up(void) {
    if (bus) sd.flush_close_unref(bus);
    bus = NULL;
}

static int connected(void) {
    if (bus) return 1;
    time_t now = time(NULL);
    // A hub can start before the desktop does.
    if (!shown[0] || (tried && now - tried < 10) || !load()) return 0;
    tried = now;
    uint8_t raw[16];
    if (sd.open_user(&bus) < 0) { bus = NULL; return 0; }
    // The window waits for these calls.
    sd.set_method_call_timeout(bus, 2000000);
    if (sd.get_bus_id(bus, raw) < 0 || sd.match_signal(bus, NULL, SERVICE, OBJECT, SERVICE, "ActionInvoked", on_action, NULL) < 0 ||
        sd.match_signal(bus, NULL, SERVICE, OBJECT, SERVICE, "NotificationReplied", on_reply, NULL) < 0 ||
        sd.match_signal(bus, NULL, SERVICE, OBJECT, SERVICE, "NotificationClosed", on_closed, NULL) < 0) { hang_up(); return 0; }
    for (int i = 0; i < 16; i++) snprintf(bus_id + 2 * i, 3, "%02x", raw[i]);
    return 1;
}

// Where to keep what is shown, and the space whose presses to take up, or none for all. Without a folder, take up none.
void threadlane_notices_start(const uint8_t *dir, uint64_t dir_len, const uint8_t *of, uint64_t of_len) {
    hang_up();
    tried = 0;
    snprintf(shown, sizeof shown, "%.*s", (int)dir_len, (const char *)dir);
    snprintf(space, sizeof space, of_len ? "%.*s/" : "", (int)of_len, (const char *)of);
}

// The oldest press as "id\nbutton\ntext". 0 means none.
uint64_t threadlane_notices_next(uint8_t *out, uint64_t room) {
    if (connected()) {
        int r;
        while ((r = sd.process(bus, NULL)) > 0) {}
        if (r < 0) hang_up();
    }
    if (!waiting) return 0;
    char *row = presses[0];
    memmove(presses, presses + 1, --waiting * sizeof *presses);
    uint64_t len = strlen(row);
    if (len > room) len = 0;
    memcpy(out, row, len);
    free(row);
    return len;
}

void threadlane_notices_remove(const uint8_t *at, uint64_t len) {
    DIR *d = connected() ? opendir(shown) : NULL;
    if (!d) return;
    char *gone = text(at, len), owner[128], id[4096];
    for (struct dirent *e; (e = readdir(d));) {
        if (e->d_name[0] == '.' || !recall(e->d_name, owner, id) || strcmp(id, gone)) continue;
        // To the one that shows it. Another service may have given the number to something else.
        sd.call_method(bus, owner, OBJECT, SERVICE, "CloseNotification", NULL, NULL, "u", (uint32_t)strtoul(e->d_name, NULL, 10));
        forget(e->d_name);
    }
    closedir(d);
    free(gone);
}

// `acts` has one button a line. Its number is what a press reports. `reply` adds one to write an answer. A desktop without
// buttons reports a press on the notification itself, or on the first button. That is why "default" is always the first.
void threadlane_notices_show(const uint8_t *id, uint64_t id_len, const uint8_t *title, uint64_t title_len, const uint8_t *line, uint64_t line_len,
                             const uint8_t *body, uint64_t body_len, const uint8_t *acts, uint64_t acts_len, uint32_t reply, uint32_t view, uint32_t may_ask) {
    (void)view; (void)may_ask;
    if (!connected()) return;
    sd_bus_message *m = NULL, *answer = NULL;
    int markup = 0, inline_reply = 0;
    if (sd.call_method(bus, SERVICE, OBJECT, SERVICE, "GetCapabilities", NULL, &answer, "") < 0) return;
    char **caps = NULL;
    sd.message_read_strv(answer, &caps);
    for (char **c = caps; c && *c; c++) {
        if (!strcmp(*c, "body-markup")) markup = 1;
        if (!strcmp(*c, "inline-reply")) inline_reply = 1;
        free(*c);
    }
    free(caps);
    answer = sd.message_unref(answer);

    char *key = text(id, id_len), *head = text(title, title_len), *names = text(acts, acts_len);
    // Room for every character as an entity.
    char *words = malloc((line_len + body_len) * 5 + 2), *w = words;
    if (!words) abort();
    for (uint64_t i = 0, all = line_len + body_len; i < all; i++) {
        if (i == line_len && line_len) *w++ = '\n';
        char c = (char)(i < line_len ? line[i] : body[i - line_len]);
        const char *entity = !markup ? NULL : c == '&' ? "&amp;" : c == '<' ? "&lt;" : c == '>' ? "&gt;" : NULL;
        if (entity) w = stpcpy(w, entity); else *w++ = c;
    }
    *w = 0;
    char *list[24] = { "default", "Open" }, numbers[8][2];
    int n = 2, k = 0;
    char *rest = names;
    for (char *name; k < 8 && (name = strsep(&rest, "\n"));) {
        if (!*name) continue;
        snprintf(numbers[k], 2, "%d", k);
        list[n++] = numbers[k++];
        list[n++] = name;
    }
    if (reply && inline_reply) { list[n++] = "inline-reply"; list[n++] = "Write an answer"; }
    else if (reply && !k) { list[n++] = "open"; list[n++] = "Open to answer"; }

    uint32_t number = 0;
    if (sd.message_new_method_call(bus, &m, SERVICE, OBJECT, SERVICE, "Notify") >= 0 &&
        sd.message_append(m, "susss", "Threadlane", 0u, "threadlane-blood", head, words) >= 0 && sd.message_append_strv(m, list) >= 0 &&
        sd.message_append(m, "a{sv}i", 0u, -1) >= 0 && sd.call(bus, m, 0, NULL, &answer) >= 0 && sd.message_read(answer, "u", &number) > 0) {
        char path[4400];
        mkdir(shown, 0700);
        snprintf(path, sizeof path, "%s/%u", shown, number);
        FILE *f = fopen(path, "w");
        if (f) { fprintf(f, "%s %s\n%s", bus_id, sd.message_get_sender(answer), key); fclose(f); }
    }
    if (answer) sd.message_unref(answer);
    if (m) sd.message_unref(m);
    free(key); free(head); free(names); free(words);
}
