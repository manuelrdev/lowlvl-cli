#include "ring.h"

#define MASK (RING_SIZE - 1)

bool ring_put(ring *r, uint8_t byte) {
    uint8_t head = r->head;
    uint8_t next = (head + 1) & MASK;
    if (next == r->tail) {
        return false;
    }
    r->data[head] = byte;
    r->head = next;
    return true;
}

bool ring_get(ring *r, uint8_t *byte) {
    uint8_t tail = r->tail;
    if (tail == r->head) {
        return false;
    }
    *byte = r->data[tail];
    r->tail = (tail + 1) & MASK;
    return true;
}

uint8_t ring_count(const ring *r) {
    return (uint8_t)(r->head - r->tail) & MASK;
}
