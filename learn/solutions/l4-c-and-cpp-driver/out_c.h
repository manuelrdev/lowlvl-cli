#ifndef OUT_C_H
#define OUT_C_H
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    volatile uint8_t *port;
    uint8_t bit;
    bool active_low;
} out_t;

static inline void out_set(out_t *o, bool on) {
    uint8_t m = (uint8_t)(1u << o->bit);
    if (on != o->active_low) *o->port = (uint8_t)(*o->port | m);
    else *o->port = (uint8_t)(*o->port & ~m);
}

static inline bool out_is_on(const out_t *o) {
    return (((*o->port >> o->bit) & 1) != 0) != o->active_low;
}

static inline void out_init(out_t *o, volatile uint8_t *port, uint8_t bit, bool active_low) {
    o->port = port;
    o->bit = bit;
    o->active_low = active_low;
    out_set(o, false);
}

#endif
