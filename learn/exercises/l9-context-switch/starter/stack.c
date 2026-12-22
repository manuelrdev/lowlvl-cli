#include <stdint.h>

uint32_t *make_stack(uint32_t *top, void (*entry)(void)) {
    (void)entry;
    return top; /* TODO */
}
