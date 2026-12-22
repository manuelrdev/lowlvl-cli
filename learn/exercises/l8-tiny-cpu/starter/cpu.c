#include "cpu.h"

bool cpu_step(cpu *c) {
    uint32_t i = load_word(c, c->pc); /* fetch */
    (void)i;
    /* TODO: decode, execute, write back, next pc */
    return false;
}
