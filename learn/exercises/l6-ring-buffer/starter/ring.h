#ifndef RING_H
#define RING_H
#include <stdbool.h>
#include <stdint.h>

#define RING_SIZE 8 /* a power of two */

typedef struct {
    volatile uint8_t data[RING_SIZE];
    volatile uint8_t head; /* changed only by ring_put() */
    volatile uint8_t tail; /* changed only by ring_get() */
} ring;

bool ring_put(ring *r, uint8_t byte);
bool ring_get(ring *r, uint8_t *byte);
uint8_t ring_count(const ring *r);

#endif
