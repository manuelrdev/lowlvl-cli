#ifndef POOL_H
#define POOL_H
#include <stdbool.h>
#include <stdint.h>

#define POOL_BLOCKS 4
#define POOL_BLOCK_SIZE 16

typedef struct {
    uint8_t blocks[POOL_BLOCKS][POOL_BLOCK_SIZE];
    bool used[POOL_BLOCKS];
} pool;

void pool_init(pool *p);
uint8_t *pool_take(pool *p);
bool pool_give(pool *p, const uint8_t *block);
uint8_t pool_free_count(const pool *p);

#endif
