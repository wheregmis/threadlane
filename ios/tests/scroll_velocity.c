#include "../ScrollVelocity.h"
#include <assert.h>
#include <stdio.h>

int main(void) {
    TLScrollVelocity regular = {0}, batched = {0};
    for (int i = 0; i <= 8; ++i) {
        double t = 123456.0 + i * 0.008;
        double y = -6000.0 * i * 0.008;
        TLScrollRecord(&regular, t, y);
    }
    // Same physical trajectory, delivered as irregular/coalesced samples
    // with repeated earlier samples. Delivery timing cannot affect the fit.
    const int order[] = {0, 1, 2, 1, 3, 3, 4, 6, 5, 7, 8};
    for (size_t j = 0; j < sizeof(order)/sizeof(order[0]); ++j) {
        int i = order[j];
        TLScrollRecord(&batched, 123456.0 + i * 0.008, -6000.0 * i * 0.008);
    }
    assert(fabs(TLScrollReleaseVelocity(&regular) + 6000.0) < 0.001);
    assert(fabs(TLScrollReleaseVelocity(&batched) + 6000.0) < 0.001);
    TLScrollRecord(&batched, 123456.2, -384.0);
    assert(TLScrollReleaseVelocity(&batched) == 0.0);

    TLScrollVelocity reverse = {0};
    TLScrollRecord(&reverse, 1.00, 0.0);
    TLScrollRecord(&reverse, 1.01, -20.0);
    TLScrollRecord(&reverse, 1.02, -40.0);
    TLScrollRecord(&reverse, 1.03, -20.0);
    TLScrollRecord(&reverse, 1.04, 0.0);
    TLScrollRecord(&reverse, 1.05, 20.0);
    assert(fabs(TLScrollReleaseVelocity(&reverse) - 2000.0) < 0.001);

    // Identical physical reversal at 60Hz and 120Hz: each 120Hz increment
    // is only 0.75pt, below the jitter margin, but the excursion is 3pt.
    for (int hz=60; hz<=120; hz*=2) {
        for (int sign=-1; sign<=1; sign+=2) {
            TLScrollVelocity turn = {0};
            int turnAt = hz/10;
            for (int i=0; i<=turnAt+hz/30; ++i) {
                double t = (double)i/hz;
                double y = i<=turnAt ? -240*t : -24+90*(t-0.1);
                TLScrollRecord(&turn, t, sign*y);
            }
            assert(fabs(TLScrollReleaseVelocity(&turn)-sign*90.0)<0.001);
        }
    }

    // Subpoint noise must not reset meaningful history, even when multiple
    // samples arrive before returning to the extremum.
    TLScrollVelocity noisy = {0};
    TLScrollRecord(&noisy, 1.00, 0.0);
    TLScrollRecord(&noisy, 1.01, -20.0);
    TLScrollRecord(&noisy, 1.02, -40.0);
    TLScrollRecord(&noisy, 1.03, -39.8);
    TLScrollRecord(&noisy, 1.04, -39.4);
    assert(noisy.direction == -1 && noisy.count == 5);
    TLScrollRecord(&noisy, 1.05, -40.2);
    assert(noisy.direction == -1 && noisy.count == 6);
    TLScrollRecord(&noisy, 1.20, -40.2);
    assert(TLScrollReleaseVelocity(&noisy)==0.0);

    TLScrollVelocity slow = {0};
    for (int i=0; i<=6; ++i) TLScrollRecord(&slow, 2.0+i*0.01, i*0.5);
    assert(fabs(TLScrollReleaseVelocity(&slow)-50.0)<0.001);
    TLScrollVelocity tiny = {0};
    TLScrollRecord(&tiny, 1.0, 0.0);
    TLScrollRecord(&tiny, 1.00001, 100.0);
    assert(TLScrollReleaseVelocity(&tiny)==0.0);
    puts("ok: timestamped fast/slow coalesced velocity, hold, reversal, duplicate and spike guards");
}
