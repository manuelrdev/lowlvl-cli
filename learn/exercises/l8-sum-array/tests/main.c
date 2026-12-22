#include <stdint.h>

int32_t sum_array(const int32_t *values, uint32_t count);

/* Not zero, so that a program that never ran cannot pass. */
volatile int32_t four = -1, negative = -1, empty = -1, saved = -1;
__attribute__((used)) static const int32_t numbers[] = {10, 20, 30, 40};
static const int32_t mixed[] = {10, -30};

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n call call_with_s0\n li a0, 0\n ecall");
}

/* Calls sum_array with a known value in s0 and stores what is left of it. */
__attribute__((naked, used)) void call_with_s0(void) {
    __asm__("addi sp, sp, -16\n sw ra, 12(sp)\n li s0, 0x5A5A\n"
            "la a0, numbers\n li a1, 4\n call sum_array\n"
            "la t0, saved\n sw s0, 0(t0)\n"
            "lw ra, 12(sp)\n addi sp, sp, 16\n ret");
}

__attribute__((used)) void test_main(void) {
    four = sum_array(numbers, 4);
    negative = sum_array(mixed, 2);
    empty = sum_array(numbers, 0);
}
