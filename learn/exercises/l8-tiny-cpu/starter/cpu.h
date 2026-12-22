#ifndef CPU_H
#define CPU_H
#include <stdbool.h>
#include <stdint.h>

#define MEMORY_BYTES 256

typedef struct {
    uint32_t x[32]; /* registers, x[0] is always 0 */
    uint32_t pc;
    uint8_t memory[MEMORY_BYTES];
} cpu;

/* little-endian words; addresses wrap around at the end of the memory */
static inline uint32_t load_word(const cpu *c, uint32_t address) {
    uint32_t v = 0;
    for (uint32_t i = 0; i < 4; i++) v |= (uint32_t)c->memory[(address + i) % MEMORY_BYTES] << (8 * i);
    return v;
}
static inline void store_word(cpu *c, uint32_t address, uint32_t value) {
    for (uint32_t i = 0; i < 4; i++) c->memory[(address + i) % MEMORY_BYTES] = (uint8_t)(value >> (8 * i));
}

bool cpu_step(cpu *c);

#endif
