#ifndef I2C_H
#define I2C_H
#include <avr/io.h>
#include <stdint.h>

static inline void i2c_go(uint8_t bits) {
    TWCR = _BV(TWINT) | _BV(TWEN) | bits;
    while (!(TWCR & _BV(TWINT))) {}
}
static inline void i2c_put(uint8_t byte) {
    TWDR = byte;
    i2c_go(0);
}

static inline void i2c_init(void) {
    TWBR = 72; /* 100 kHz at 16 MHz */
}

/* writes one register */
static inline void i2c_write(uint8_t address, uint8_t reg, uint8_t value) {
    i2c_go(_BV(TWSTA));
    i2c_put((uint8_t)(address << 1));
    i2c_put(reg);
    i2c_put(value);
    TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
}

/* reads n registers, starting at reg */
static inline void i2c_read(uint8_t address, uint8_t reg, uint8_t *data, uint8_t n) {
    i2c_go(_BV(TWSTA));
    i2c_put((uint8_t)(address << 1));
    i2c_put(reg);
    i2c_go(_BV(TWSTA));
    i2c_put((uint8_t)(address << 1 | 1));
    while (n--) {
        i2c_go(n ? _BV(TWEA) : 0);
        *data++ = TWDR;
    }
    TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
}

#endif
