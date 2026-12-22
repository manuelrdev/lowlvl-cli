#include "bme280.h"
#include "i2c.h"
#include <util/delay.h>

static void put(char c) {
    while (!(UCSR0A & _BV(UDRE0))) {}
    UDR0 = c;
}
static void line(const char *name, int16_t v) {
    char b[7];
    uint8_t i = 6;
    uint16_t u = v < 0 ? (uint16_t)-v : (uint16_t)v;
    b[i] = 0;
    do b[--i] = (char)('0' + u % 10); while (u /= 10);
    while (*name) put(*name++);
    if (v < 0) put('-');
    while (b[i]) put(b[i++]);
    put('\n');
}

int main(void) {
    UBRR0 = 8; /* 115200 baud */
    UCSR0B = _BV(TXEN0);
    i2c_init();
    bme280_init();
    uint8_t control = 0;
    i2c_read(0x77, 0xF4, &control, 1);
    line("control ", control);
    for (;;) {
        int16_t t = bme280_centi_c();
        line("T ", (t < 0 ? t - 5 : t + 5) / 10); /* tenths of a degree */
        _delay_ms(50);
    }
}
