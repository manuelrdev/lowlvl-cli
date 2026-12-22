#include "pool.h"
#include <stddef.h>

void pool_init(pool *p) {
    for (int i = 0; i < POOL_BLOCKS; i++) {
        p->used[i] = false;
    }
}

uint8_t *pool_take(pool *p) {
    for (int i = 0; i < POOL_BLOCKS; i++) {
        if (!p->used[i]) {
            p->used[i] = true;
            return p->blocks[i];
        }
    }
    return NULL;
}

bool pool_give(pool *p, const uint8_t *block) {
    for (int i = 0; i < POOL_BLOCKS; i++) {
        if (block == p->blocks[i]) {
            if (!p->used[i]) {
                return false;
            }
            p->used[i] = false;
            return true;
        }
    }
    return false;
}

uint8_t pool_free_count(const pool *p) {
    uint8_t n = 0;
    for (int i = 0; i < POOL_BLOCKS; i++) {
        n += !p->used[i];
    }
    return n;
}
