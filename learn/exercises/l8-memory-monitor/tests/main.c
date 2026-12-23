#include <stdint.h>

void print_hex(uint32_t value);
uint32_t dump(const uint32_t *words, uint32_t count);

/* Not the right answers, so that a program that never ran cannot pass. */
volatile uint32_t sum = 1, none = 1, saved = 1;
__attribute__((used)) static const uint32_t words[] = {0xdeadbeef, 0x0000000a, 0xffffffff};

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n li a0, 0\n ecall");
}

/* Calls dump with known values in s0 to s2 and adds up what is left of them. */
__attribute__((naked, used)) static uint32_t dump_with_s(void) {
    __asm__("addi sp, sp, -16\n sw ra, 12(sp)\n sw s0, 8(sp)\n sw s1, 4(sp)\n sw s2, 0(sp)\n"
            "li s0, 0x1000\n li s1, 0x100\n li s2, 0x11\n"
            "la a0, words\n li a1, 3\n call dump\n"
            "la t0, sum\n sw a0, 0(t0)\n"
            "add a0, s0, s1\n add a0, a0, s2\n"
            "lw ra, 12(sp)\n lw s0, 8(sp)\n lw s1, 4(sp)\n lw s2, 0(sp)\n addi sp, sp, 16\n ret");
}

static void bar(void) { *(volatile uint8_t *)0x10000000 = '|'; }

__attribute__((used)) void test_main(void) {
    print_hex(0x0129af00);
    bar();
    saved = dump_with_s();
    none = dump(words, 0);
    bar();
}
