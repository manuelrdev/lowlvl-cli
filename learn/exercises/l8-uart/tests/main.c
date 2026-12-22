#include <stdint.h>

__attribute__((naked, section(".init"))) void _start(void) {
    __asm__("la sp, __stack\n call test_main\n li a0, 0\n ecall");
}

uint32_t send_text(const char *text);
uint32_t receive(void);

volatile uint32_t length = 99, received; /* read by the checker */

__attribute__((used)) void test_main(void) {
    length = send_text("ready\n");
    for (int i = 0; i < 3; i++) {
        char text[] = "[ ]";
        text[1] = (char)receive();
        received++;
        send_text(text);
    }
}
