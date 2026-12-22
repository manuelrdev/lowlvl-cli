// SPDX-License-Identifier: Apache-2.0
// Startup code, stack, .data, .bss, recursion, UART and GPIO on the RV32I core.
#include <stdint.h>
#define UART ((volatile uint8_t *)0x10000000)
#define GPIO ((volatile uint32_t *)0x10010000)
extern uint32_t __bss[], __bss_end[];
uint32_t result;
static uint32_t weight = 2;

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call start_c\n ecall");
}
static void putch(char c) { while (!(UART[5] & 0x20)) {} UART[0] = (uint8_t)c; }
static void print(const char *s) { while (*s) putch(*s++); }
static void number(uint32_t v) {            // no divide instruction in RV32I
    static const uint32_t tens[] = {1000, 100, 10, 1};
    int seen = 0;
    for (int i = 0; i < 4; i++) {
        char d = '0';
        while (v >= tens[i]) { v -= tens[i]; d++; }
        if (d != '0' || seen || i == 3) { putch(d); seen = 1; }
    }
}
__attribute__((noinline)) uint32_t fib(uint32_t n) { return n < weight ? n : fib(n - 1) + fib(n - 2); }

uint32_t start_c(void) {
    for (uint32_t *p = __bss; p < __bss_end; p++) *p = 0;
    result = fib(15);
    print("fib(15)="); number(result); putch('\n');
    while (UART[5] & 1) { char c = (char)UART[0]; putch(c >= 'a' && c <= 'z' ? c - 32 : c); }
    putch('\n');
    GPIO[2] = 0xF0;
    GPIO[0] = (GPIO[1] & 0xF) << 4;
    return 42;
}
