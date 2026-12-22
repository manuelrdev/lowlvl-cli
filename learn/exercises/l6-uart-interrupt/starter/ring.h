#ifndef RING_H
#define RING_H
#include <stdbool.h>
#include <stdint.h>

#define RING_SIZE 32 /* a power of two */

typedef struct {
    volatile uint8_t data[RING_SIZE];
    volatile uint8_t head, tail;
} ring;

static inline bool ring_put(ring *r, uint8_t byte) {
    uint8_t head = r->head, next = (head + 1) & (RING_SIZE - 1);
    if (next == r->tail) return false;
    r->data[head] = byte;
    r->head = next;
    return true;
}

static inline bool ring_get(ring *r, uint8_t *byte) {
    uint8_t tail = r->tail;
    if (tail == r->head) return false;
    *byte = r->data[tail];
    r->tail = (tail + 1) & (RING_SIZE - 1);
    return true;
}

#endif
