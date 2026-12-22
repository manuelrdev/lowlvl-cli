#include "lowlvl_test.h"
#include "pool.h"

int main(void) {
    static pool p;
    memset(&p, 1, sizeof p);
    pool_init(&p);
    CHECK_EQ("free blocks after pool_init", pool_free_count(&p), 4);

    uint8_t *b[4];
    int missing = 0, shared = 0;
    for (int i = 0; i < 4; i++) {
        b[i] = pool_take(&p);
        missing += b[i] == NULL;
    }
    CHECK_EQ("missing blocks among the first four", missing, 0);
    if (missing) return test_done();
    for (int i = 0; i < 4; i++) memset(b[i], i + 1, POOL_BLOCK_SIZE);
    for (int i = 0; i < 4; i++)
        for (int k = 0; k < POOL_BLOCK_SIZE; k++) shared += b[i][k] != i + 1;
    CHECK_EQ("bytes shared between two blocks", shared, 0);
    CHECK("the fifth block is NULL", pool_take(&p) == NULL);

    CHECK("a block can be given back", pool_give(&p, b[2]));
    CHECK("giving it back twice is refused", !pool_give(&p, b[2]));
    CHECK_EQ("free blocks after that", pool_free_count(&p), 1);
    CHECK("the free block is used again", pool_take(&p) == b[2]);

    uint8_t other[POOL_BLOCK_SIZE];
    CHECK("a foreign pointer is refused", !pool_give(&p, other));
    CHECK("the middle of a block is refused", !pool_give(&p, b[1] + 4));
    CHECK("NULL is refused", !pool_give(&p, NULL));
    CHECK_EQ("free blocks at the end", pool_free_count(&p), 0);
    return test_done();
}
