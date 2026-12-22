#include "bus.h"
#include <avr/io.h>

static void put(char c) {
    while (!(UCSR0A & _BV(UDRE0))) {}
    UDR0 = c;
}
static void str(const char *s) {
    while (*s) put(*s++);
}
static void line(const char *name, uint8_t v) {
    static const char digits[] = "0123456789abcdef";
    str(name);
    put(digits[v >> 4]);
    put(digits[v & 15]);
    put('\n');
}

int main(void) {
    UBRR0 = 8; /* 115200 baud */
    UCSR0B = _BV(TXEN0);
    spi_init();
    i2c_init();
    str("start\n");
    for (uint8_t i = 0; i < 2; i++) {
        line("SPI ", spi_read_reg(0xD0));
        line("I2C ", i2c_read_reg(0x77, 0xD0));
    }
    for (;;) {}
}
