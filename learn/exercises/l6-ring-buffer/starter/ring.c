#include "ring.h"

bool ring_put(ring *r, uint8_t byte) {
    (void)r; (void)byte;
    return false; /* TODO */
}

bool ring_get(ring *r, uint8_t *byte) {
    (void)r; (void)byte;
    return false; /* TODO */
}

uint8_t ring_count(const ring *r) {
    (void)r;
    return 0; /* TODO */
}
