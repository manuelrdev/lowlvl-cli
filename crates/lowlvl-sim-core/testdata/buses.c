// SPDX-License-Identifier: Apache-2.0
// Reads the BME280's chip id (0xD0) and raw temperature (0xFA..) over I2C and SPI.
#include <avr/io.h>
static void put(char c) { while (!(UCSR0A & _BV(UDRE0))) {} UDR0 = c; }
static void str(const char *s) { while (*s) put(*s++); }
static void hex(uint32_t v) {
    char seen = 0;
    for (int8_t i = 28; i >= 0; i -= 4) {
        uint8_t d = (v >> i) & 15;
        if (d || seen || !i) { put(d < 10 ? '0' + d : 'a' + d - 10); seen = 1; }
    }
}
static void twi(uint8_t c) { TWCR = c | _BV(TWINT) | _BV(TWEN); while (!(TWCR & _BV(TWINT))) {} }
static void twi_byte(uint8_t b) { TWDR = b; twi(0); }
static void i2c_read(uint8_t reg, uint8_t *to, uint8_t n) {
    twi(_BV(TWSTA)); twi_byte(0x77 << 1); twi_byte(reg);
    twi(_BV(TWSTA)); twi_byte(0x77 << 1 | 1);
    while (n--) { twi(n ? _BV(TWEA) : 0); *to++ = TWDR; }
    TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
}
static uint8_t xfer(uint8_t b) { SPDR = b; while (!(SPSR & _BV(SPIF))) {} return SPDR; }
static void spi_read(uint8_t reg, uint8_t *to, uint8_t n) {
    PORTB &= ~_BV(PB2); xfer(reg | 0x80);
    while (n--) *to++ = xfer(0);
    PORTB |= _BV(PB2);
}
static void show(const char *name, void (*read)(uint8_t, uint8_t *, uint8_t)) {
    uint8_t id, t[3];
    read(0xD0, &id, 1); read(0xFA, t, 3);
    str(name); hex(id); put(' ');
    hex((uint32_t)t[0] << 12 | (uint16_t)t[1] << 4 | t[2] >> 4); put('\n');
}
int main(void) {
    uint8_t id;
    UBRR0 = 1; UCSR0B = _BV(TXEN0);
    TWBR = 72;
    PORTB |= _BV(PB2); DDRB |= _BV(PB2) | _BV(PB3) | _BV(PB5);
    SPCR = _BV(SPE) | _BV(MSTR);
    show("I2C ", i2c_read);
    show("SPI ", spi_read);
    SPCR = _BV(SPE) | _BV(MSTR) | _BV(CPHA);
    spi_read(0xD0, &id, 1); str("BAD "); hex(id);
    SPCR = _BV(SPE) | _BV(MSTR);
    xfer(0xD0); put(' '); hex(xfer(0)); put('\n');
    for (;;) {}
}
