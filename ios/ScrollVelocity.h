#ifndef THREADLANE_SCROLL_VELOCITY_H
#define THREADLANE_SCROLL_VELOCITY_H
#include <math.h>
#include <stddef.h>
#include <string.h>

// A short, bounded, timestamped history of actual UIKit touch samples. UIKit
// callbacks can arrive in batches or be delayed by main-thread work. Sample
// timestamps, not callback delivery time, determine the release velocity.
typedef struct { double t, y; } TLScrollSample;
typedef struct {
    TLScrollSample samples[32];
    size_t count;
    double lastMotion;
    int direction;
    TLScrollSample turningPoint;
} TLScrollVelocity;

static inline void TLScrollRecord(TLScrollVelocity *s, double t, double y) {
    if (!isfinite(t) || !isfinite(y)) return;
    if (s->count) {
        TLScrollSample last = s->samples[s->count - 1];
        // Coalesced arrays can repeat the already-recorded sample. Ignore
        // duplicates and out-of-order timestamps, not the latest actual point.
        if (t <= last.t) return;
        double delta = y - last.y;
        if (fabs(delta) >= 0.1) s->lastMotion = t;
        // Measure reversal from the furthest point in the current direction,
        // not the last sample. A 120Hz slow reversal may travel less than one
        // point per sample yet exceed the jitter margin across several samples.
        double excursion = y - s->turningPoint.y;
        if (!s->direction) {
            if (fabs(excursion) >= 1.0) {
                s->direction = excursion > 0 ? 1 : -1;
                s->turningPoint = (TLScrollSample){ t, y };
            }
        } else if (excursion * s->direction > 0) {
            s->turningPoint = (TLScrollSample){ t, y };
        } else if (excursion * s->direction <= -1.0) {
            // Keep the turning point and the entire new-direction history,
            // including small increments before crossing the margin.
            size_t keep = 0;
            while (keep < s->count && s->samples[keep].t < s->turningPoint.t) ++keep;
            memmove(s->samples, s->samples + keep, (s->count - keep) * sizeof(s->samples[0]));
            s->count -= keep;
            s->direction = -s->direction;
            s->turningPoint = (TLScrollSample){ t, y };
        }
    } else {
        s->lastMotion = t;
        s->turningPoint = (TLScrollSample){ t, y };
    }
    if (s->count == sizeof(s->samples) / sizeof(s->samples[0])) {
        memmove(s->samples, s->samples + 1, (s->count - 1) * sizeof(s->samples[0]));
        --s->count;
    }
    s->samples[s->count++] = (TLScrollSample){ t, y };
}

// Recent weighted linear fit, in points/sec. About 70ms of touch history
// spans several 60Hz/120Hz samples without retaining velocity after a hold.
// The latest measurements receive the largest weight. Work relative to the
// most recent point and timestamp to avoid cancellation on long device uptime.
static inline double TLScrollReleaseVelocity(const TLScrollVelocity *s) {
    if (s->count < 2) return 0.0;
    TLScrollSample end = s->samples[s->count - 1];
    if (end.t - s->lastMotion > 0.08) return 0.0;
    double sw = 0, st = 0, sy = 0, stt = 0, sty = 0, span = 0;
    for (size_t i = 0; i < s->count; ++i) {
        double t = s->samples[i].t - end.t;
        if (t < -0.07 || t > 0.0) continue;
        double y = s->samples[i].y - end.y;
        double w = 1.0 + 3.0 * (1.0 + t / 0.07);
        sw += w; st += w * t; sy += w * y;
        stt += w * t * t; sty += w * t * y;
        if (-t > span) span = -t;
    }
    double denom = sw * stt - st * st;
    if (span < 0.004 || denom <= 1e-10) return 0.0;
    double velocity = (sw * sty - st * sy) / denom;
    // Reject implausible numeric spikes, not ordinary fast swipes. This is
    // more than five times the old 3,000pt/s ceiling.
    if (!isfinite(velocity)) return 0.0;
    return fmax(-16000.0, fmin(16000.0, velocity));
}
#endif
