// Linux shows notifications through the desktop's own service, see notify_linux in alerts.blood. These only let the
// program link there without notify.m.
#include <stdint.h>
void threadlane_notices_start(void) {}
uint64_t threadlane_notices_next(uint8_t *out, uint64_t room) { (void)out; (void)room; return 0; }
void threadlane_notices_remove(const uint8_t *id, uint64_t id_len) { (void)id; (void)id_len; }
void threadlane_notices_show(const uint8_t *id, uint64_t id_len, const uint8_t *title, uint64_t title_len, const uint8_t *line, uint64_t line_len,
                             const uint8_t *body, uint64_t body_len, const uint8_t *acts, uint64_t acts_len, uint32_t reply, uint32_t view, uint32_t may_ask) {
    (void)id; (void)id_len; (void)title; (void)title_len; (void)line; (void)line_len; (void)body; (void)body_len; (void)acts; (void)acts_len;
    (void)reply; (void)view; (void)may_ask;
}
