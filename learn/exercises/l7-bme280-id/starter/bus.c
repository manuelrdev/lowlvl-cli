#include "bus.h"
#include <avr/io.h>

/* SPI mode 0, clock / 4; chip select is PB2, idle high. */
void spi_init(void) {
    PORTB |= _BV(PB2);
    DDRB |= _BV(PB2) | _BV(PB3) | _BV(PB5);
    SPCR = _BV(SPE) | _BV(MSTR);
}

/* 100 kHz with a 16 MHz clock. */
void i2c_init(void) {
    TWBR = 72;
}

uint8_t spi_read_reg(uint8_t reg) {
    /* TODO: select the chip, send reg with bit 7 set, read one byte, release. */
    (void)reg;
    return 0;
}

uint8_t i2c_read_reg(uint8_t address, uint8_t reg) {
    /* TODO: write the register number, then read one byte. */
    (void)address;
    (void)reg;
    return 0;
}
