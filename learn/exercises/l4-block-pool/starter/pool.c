#include "pool.h"
#include <stddef.h>

void pool_init(pool *p) {
    (void)p; /* TODO */
}

uint8_t *pool_take(pool *p) {
    (void)p;
    return NULL; /* TODO */
}

bool pool_give(pool *p, const uint8_t *block) {
    (void)p; (void)block;
    return false; /* TODO */
}

uint8_t pool_free_count(const pool *p) {
    (void)p;
    return 0; /* TODO */
}
