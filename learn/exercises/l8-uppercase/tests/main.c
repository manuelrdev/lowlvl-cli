#include <stdint.h>

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n li a0, 0\n ecall");
}

void to_upper(char *text);

volatile char before, after; /* read by the checker */
static char first[] = "ahello, RISC-V 32!\0z";
static char edges[] = "@[`{az|";
static char nothing[] = "";

static void print(const char *s) {
    while (*s) *(volatile uint8_t *)0x10000000 = (uint8_t)*s++;
    *(volatile uint8_t *)0x10000000 = '\n';
}

__attribute__((used)) void test_main(void) {
    to_upper(first + 1);
    print(first + 1);
    to_upper(edges);
    print(edges);
    to_upper(nothing);
    print(nothing);
    before = first[0];
    after = first[sizeof first - 2];
}
