#include <stdint.h>

extern uint32_t __stack;
void _start(void);

#define KEEP __attribute__((section(".noinit")))
/* Outside .data and .bss: the start-up code must leave these alone. */
__attribute__((section(".noinit.first"))) uint32_t guard; /* directly behind .bss */
KEEP uint32_t starts, data_first, bss_first, data_second, bss_second, stack_ok;

uint32_t numbers[5] = {11, 22, 33, 44, 55};
uint32_t zeros[7];

int main(void) {
    volatile uint32_t *n = numbers, *z = zeros;
    uint32_t sum = 0, data_ok = 1;
    for (uint32_t i = 0; i < 5; i++) data_ok &= n[i] == (i + 1) + ((i + 1) << 3) + ((i + 1) << 1);
    for (uint32_t i = 0; i < 7; i++) sum |= z[i];

    if (starts != 0xB007u) {
        starts = 0xB007u;
        guard = 0x600DF00Du;
        data_first = data_ok;
        bss_first = sum == 0;
        for (uint32_t i = 0; i < 5; i++) n[i] = 0xFFFFFFFFu; /* leave a mess behind */
        for (uint32_t i = 0; i < 7; i++) z[i] = 0xFFFFFFFFu;
        _start();
    }
    data_second = data_ok;
    bss_second = sum == 0;
    uint32_t local;
    stack_ok = (uint32_t)&__stack - (uint32_t)&local < 128;
    return 42;
}
