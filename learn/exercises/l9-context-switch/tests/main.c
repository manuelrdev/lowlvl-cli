#include <stdint.h>

void switch_context(uint32_t **save_sp, uint32_t *next_sp);
uint32_t *make_stack(uint32_t *top, void (*entry)(void));

/* Read by the checker. */
volatile uint32_t damaged = 99, misaligned = 99, outside = 99;

#define WORDS 256
static uint32_t stacks[2][WORDS + 8] __attribute__((aligned(16)));
static uint32_t *sp_of[3]; /* A, B, main */
static uint32_t bad;
uint32_t unaligned; /* written from assembly */

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n li a0, 0\n ecall");
}

static void put(char c) { *(volatile uint8_t *)0x10000000 = (uint8_t)c; }

/* Fills s0 to s11 with seed + n, switches, and returns a value that is not 0
   if one of them has changed. */
__attribute__((naked, used)) uint32_t switch_and_compare(uint32_t **save, uint32_t *next, uint32_t seed) {
    (void)save; (void)next; (void)seed;
    __asm__("addi sp, sp, -64\n sw ra, 0(sp)\n sw s0, 4(sp)\n sw s1, 8(sp)\n sw s2, 12(sp)\n sw s3, 16(sp)\n"
            "sw s4, 20(sp)\n sw s5, 24(sp)\n sw s6, 28(sp)\n sw s7, 32(sp)\n sw s8, 36(sp)\n sw s9, 40(sp)\n"
            "sw s10, 44(sp)\n sw s11, 48(sp)\n sw a2, 52(sp)\n"
            "addi s0, a2, 0\n addi s1, a2, 1\n addi s2, a2, 2\n addi s3, a2, 3\n addi s4, a2, 4\n addi s5, a2, 5\n"
            "addi s6, a2, 6\n addi s7, a2, 7\n addi s8, a2, 8\n addi s9, a2, 9\n addi s10, a2, 10\n addi s11, a2, 11\n"
            "call switch_context\n"
            "lw a2, 52(sp)\n li a0, 0\n"
            "sub t0, s0, a2\n or a0, a0, t0\n"
            "addi t0, s1, -1\n sub t0, t0, a2\n or a0, a0, t0\n addi t0, s2, -2\n sub t0, t0, a2\n or a0, a0, t0\n"
            "addi t0, s3, -3\n sub t0, t0, a2\n or a0, a0, t0\n addi t0, s4, -4\n sub t0, t0, a2\n or a0, a0, t0\n"
            "addi t0, s5, -5\n sub t0, t0, a2\n or a0, a0, t0\n addi t0, s6, -6\n sub t0, t0, a2\n or a0, a0, t0\n"
            "addi t0, s7, -7\n sub t0, t0, a2\n or a0, a0, t0\n addi t0, s8, -8\n sub t0, t0, a2\n or a0, a0, t0\n"
            "addi t0, s9, -9\n sub t0, t0, a2\n or a0, a0, t0\n addi t0, s10, -10\n sub t0, t0, a2\n or a0, a0, t0\n"
            "addi t0, s11, -11\n sub t0, t0, a2\n or a0, a0, t0\n"
            "lw ra, 0(sp)\n lw s0, 4(sp)\n lw s1, 8(sp)\n lw s2, 12(sp)\n lw s3, 16(sp)\n lw s4, 20(sp)\n"
            "lw s5, 24(sp)\n lw s6, 28(sp)\n lw s7, 32(sp)\n lw s8, 36(sp)\n lw s9, 40(sp)\n lw s10, 44(sp)\n"
            "lw s11, 48(sp)\n addi sp, sp, 64\n ret");
}

static void task(uint32_t me) {
    for (uint32_t i = 0; i < 3; i++) {
        put((char)('A' + me));
        put((char)('0' + i));
        put(' ');
        uint32_t to = me == 0 ? 1 : i == 2 ? 2 : 0;
        bad |= switch_and_compare(&sp_of[me], sp_of[to], (me + 1) << 12 | i << 8);
    }
    for (;;) {}
}
__attribute__((used)) void task_a(void) { task(0); }
__attribute__((used)) void task_b(void) { task(1); }

/* The first instructions of a task, before the compiler moves sp. */
__attribute__((naked)) static void enter_a(void) {
    __asm__("andi t0, sp, 15\n la t1, unaligned\n lw t2, 0(t1)\n or t2, t2, t0\n sw t2, 0(t1)\n j task_a");
}
__attribute__((naked)) static void enter_b(void) {
    __asm__("andi t0, sp, 15\n la t1, unaligned\n lw t2, 0(t1)\n or t2, t2, t0\n sw t2, 0(t1)\n j task_b");
}

__attribute__((used)) void test_main(void) {
    for (uint32_t s = 0; s < 2; s++)
        for (uint32_t i = 0; i < WORDS + 8; i++) stacks[s][i] = 0xA5A5A5A5u;
    /* 4 words below and above each stack must stay as they are */
    sp_of[0] = make_stack(&stacks[0][4 + WORDS], enter_a);
    sp_of[1] = make_stack(&stacks[1][4 + WORDS], enter_b);
    bad |= switch_and_compare(&sp_of[2], sp_of[0], 0x7000);
    for (const char *s = "end\n"; *s; s++) put(*s);
    uint32_t changed = 0;
    for (uint32_t s = 0; s < 2; s++)
        for (uint32_t i = 0; i < 4; i++)
            changed += (stacks[s][i] != 0xA5A5A5A5u) + (stacks[s][4 + WORDS + i] != 0xA5A5A5A5u);
    outside = changed;
    damaged = bad;
    misaligned = unaligned;
}
