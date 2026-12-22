#include <stdint.h>

/* char, so that the compiler does not take the alignment for granted */
extern char __data_load, __data_start, __data_end, __bss_start, __bss_end, __stack;
extern void _start(void);

extern volatile uint8_t last_data, last_zero; /* tail.c */

static const uint32_t constant[2] = {77, 78};
uint32_t initialized = 1234;
uint8_t odd = 5; /* .data is not a multiple of 4 on its own */
uint32_t cleared[3];
__attribute__((common)) uint8_t shared_flag; /* the linker collects it as COMMON */

/* Results for the checker. They are in .data so that they exist in any case. */
uint32_t code_at = 9, constant_ok = 9, data_ok = 9, data_value = 9, load_ok = 9;
uint32_t bss_ok = 9, common_ok = 9, bss_value = 9, aligned = 9, stack_at = 9;

static uint32_t in_flash(const volatile void *p) { return (uint32_t)p - 0x80000000u < 0x10000u; }
static uint32_t in_ram(const volatile void *p) { return (uint32_t)p - 0x80010000u < 0x4000u; }

int main(void) {
    volatile uint32_t *values = cleared, *start = &initialized;
    code_at = (uint32_t)&_start & 0xFFFF0000u;
    constant_ok = in_flash(constant) && ((volatile const uint32_t *)constant)[1] == 78;
    data_ok = in_ram(&initialized) && in_ram(&odd) && *(volatile uint8_t *)&odd == 5;
    data_value = *start;
    load_ok = in_flash(&__data_load);
    bss_ok = in_ram(cleared);
    uint32_t begin = (uint32_t)&__bss_start, end = (uint32_t)&__bss_end;
    common_ok = (uint32_t)&shared_flag - begin < end - begin;
    aligned = (((uint32_t)&__data_load | (uint32_t)&__data_start | (uint32_t)&__data_end | begin | end) & 3) == 0;
    bss_value = values[0] | values[1] | values[2] | last_zero | (last_data != 1);
    stack_at = (uint32_t)&__stack;
    return 0;
}
