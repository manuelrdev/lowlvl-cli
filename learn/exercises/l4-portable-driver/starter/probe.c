#include "probe.h"

probe_status probe_init(probe_t *p, probe_read_fn read, void *ctx, int16_t offset) {
    (void)p; (void)read; (void)ctx; (void)offset;
    return PROBE_NO_ANSWER; /* TODO */
}

probe_status probe_tenths(const probe_t *p, int16_t *tenths) {
    (void)p; (void)tenths;
    return PROBE_NO_ANSWER; /* TODO */
}
