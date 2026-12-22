#include <stdint.h>

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n li a0, 0\n ecall");
}

uint32_t multiply(uint32_t a, uint32_t b);

/* Not the expected values, so that a program that never ran cannot pass. */
volatile uint32_t small = 9, zero = 9, one = 9, large = 9, wrap = 9;

__attribute__((used)) void test_main(void) {
    small = multiply(6, 7);
    zero = multiply(0, 12345);
    one = multiply(1, 0xFFFFFFFF);
    large = multiply(100000, 100000);
    wrap = multiply(0xFFFFFFFF, 0xFFFFFFFF);
}
