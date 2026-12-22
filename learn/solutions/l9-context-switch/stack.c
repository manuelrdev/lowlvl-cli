#include <stdint.h>

uint32_t *make_stack(uint32_t *top, void (*entry)(void)) {
    uint32_t *sp = top - 16;
    for (int i = 1; i < 16; i++) {
        sp[i] = 0;
    }
    sp[0] = (uint32_t)entry;
    return sp;
}
