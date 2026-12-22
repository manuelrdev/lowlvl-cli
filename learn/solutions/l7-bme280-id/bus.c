#include "bus.h"
#include <avr/io.h>

void spi_init(void) {
    PORTB |= _BV(PB2);
    DDRB |= _BV(PB2) | _BV(PB3) | _BV(PB5);
    SPCR = _BV(SPE) | _BV(MSTR);
}

void i2c_init(void) {
    TWBR = 72;
}

static uint8_t xfer(uint8_t out) {
    SPDR = out;
    while (!(SPSR & _BV(SPIF))) {}
    return SPDR;
}

uint8_t spi_read_reg(uint8_t reg) {
    PORTB &= ~_BV(PB2);
    xfer(reg | 0x80);
    uint8_t v = xfer(0);
    PORTB |= _BV(PB2);
    return v;
}

static void twi(uint8_t control) {
    TWCR = control | _BV(TWINT) | _BV(TWEN);
    while (!(TWCR & _BV(TWINT))) {}
}

static void twi_send(uint8_t byte) {
    TWDR = byte;
    twi(0);
}

uint8_t i2c_read_reg(uint8_t address, uint8_t reg) {
    twi(_BV(TWSTA));
    twi_send(address << 1);
    twi_send(reg);
    twi(_BV(TWSTA));
    twi_send(address << 1 | 1);
    twi(0); /* one byte, answered with NACK */
    uint8_t v = TWDR;
    TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
    return v;
}
