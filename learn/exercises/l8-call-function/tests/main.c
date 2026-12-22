#include <stdint.h>

void apply(int32_t *values, uint32_t count, int32_t (*f)(int32_t));

/* Read by the checker. Not the expected values at first. */
volatile int32_t numbers[4] = {3, 10, 0, -5};
volatile uint32_t last = 1, calls, misaligned, calls_empty = 9, damaged = 9, sp_change = 9;
volatile uint32_t saved_ra;

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call run\n call finish\n li a0, 0\n ecall");
}

/* 2 x + 1, or 2 x + 1 for negative numbers too; overwrites everything a C
   function may overwrite */
__attribute__((naked, used)) int32_t twice_plus_one(int32_t x) {
    (void)x;
    __asm__("la t0, calls\n lw t1, 0(t0)\n addi t1, t1, 1\n sw t1, 0(t0)\n"
            "andi t2, sp, 15\n la t0, misaligned\n lw t1, 0(t0)\n or t1, t1, t2\n sw t1, 0(t0)\n"
            "slli a0, a0, 1\n addi a0, a0, 1\n"
            "li a1, -1\n li a2, -1\n li a3, -1\n li a4, -1\n li a5, -1\n li a6, -1\n li a7, -1\n"
            "li t0, -1\n li t1, -1\n li t2, -1\n li t3, -1\n li t4, -1\n li t5, -1\n li t6, -1\n"
            "ret");
}

/* Fills s0 to s11, calls apply() twice and compares. */
__attribute__((naked, used)) void run(void) {
    __asm__("la t0, saved_ra\n sw ra, 0(t0)\n"
            "li s0, 100\n li s1, 101\n li s2, 102\n li s3, 103\n li s4, 104\n li s5, 105\n"
            "li s6, 106\n li s7, 107\n li s8, 108\n li s9, 109\n li s10, 110\n li s11, 111\n"
            "la a0, numbers\n li a1, 0\n la a2, twice_plus_one\n call apply\n"
            "la t0, calls\n lw t1, 0(t0)\n la t0, calls_empty\n sw t1, 0(t0)\n"
            "la a0, numbers\n li a1, 4\n la a2, twice_plus_one\n call apply\n"
            "la t0, __stack\n sub t0, t0, sp\n la t1, sp_change\n sw t0, 0(t1)\n"
            "la sp, __stack\n"
            "li t0, 0\n"
            "addi t1, s0, -100\n or t0, t0, t1\n addi t1, s1, -101\n or t0, t0, t1\n"
            "addi t1, s2, -102\n or t0, t0, t1\n addi t1, s3, -103\n or t0, t0, t1\n"
            "addi t1, s4, -104\n or t0, t0, t1\n addi t1, s5, -105\n or t0, t0, t1\n"
            "addi t1, s6, -106\n or t0, t0, t1\n addi t1, s7, -107\n or t0, t0, t1\n"
            "addi t1, s8, -108\n or t0, t0, t1\n addi t1, s9, -109\n or t0, t0, t1\n"
            "addi t1, s10, -110\n or t0, t0, t1\n addi t1, s11, -111\n or t0, t0, t1\n"
            "la t1, damaged\n sw t0, 0(t1)\n"
            "la t0, saved_ra\n lw ra, 0(t0)\n ret");
}

__attribute__((used)) void finish(void) {
    last = (uint32_t)numbers[3];
}
