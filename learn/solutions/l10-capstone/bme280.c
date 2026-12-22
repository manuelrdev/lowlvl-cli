#include "bme280.h"
#include <avr/io.h>

#define ADDRESS 0x77

static uint16_t t1;
static int16_t t2, t3;

/* One step on the bus. True if it ended with the expected status. */
static bool step(uint8_t bits, uint8_t status) {
    TWCR = _BV(TWINT) | _BV(TWEN) | bits;
    for (uint16_t i = 0; i < 2000; i++) {
        if (TWCR & _BV(TWINT)) {
            return (TWSR & 0xF8) == status;
        }
    }
    return false;
}

static bool put(uint8_t byte, uint8_t status) {
    TWDR = byte;
    return step(0, status);
}

static void stop(void) {
    TWCR = _BV(TWINT) | _BV(TWEN) | _BV(TWSTO);
}

static bool write_register(uint8_t reg, uint8_t value) {
    bool ok = step(_BV(TWSTA), 0x08) && put(ADDRESS << 1, 0x18) && put(reg, 0x28) && put(value, 0x28);
    stop();
    return ok;
}

static bool read_registers(uint8_t reg, uint8_t *data, uint8_t n) {
    bool ok = step(_BV(TWSTA), 0x08) && put(ADDRESS << 1, 0x18) && put(reg, 0x28)
           && step(_BV(TWSTA), 0x10) && put(ADDRESS << 1 | 1, 0x40);
    while (ok && n--) {
        ok = n ? step(_BV(TWEA), 0x50) : step(0, 0x58);
        *data++ = TWDR;
    }
    stop();
    return ok;
}

bool bme280_init(void) {
    uint8_t d[6];
    TWBR = 72; /* 100 kHz */
    if (!read_registers(0xD0, d, 1) || d[0] != 0x60 || !read_registers(0x88, d, 6)) {
        return false;
    }
    t1 = (uint16_t)((uint16_t)d[1] << 8 | d[0]);
    t2 = (int16_t)((uint16_t)d[3] << 8 | d[2]);
    t3 = (int16_t)((uint16_t)d[5] << 8 | d[4]);
    return write_register(0xF4, 0x27);
}

bool bme280_read(int16_t *tenths) {
    uint8_t d[3];
    if (!read_registers(0xFA, d, 3)) {
        return false;
    }
    uint32_t raw = (uint32_t)d[0] << 12 | (uint16_t)d[1] << 4 | d[2] >> 4;
    float a = (raw / 16384.0f - t1 / 1024.0f) * t2;
    float b = raw / 131072.0f - t1 / 8192.0f;
    float t = (a + b * b * t3) / 512;
    *tenths = (int16_t)(t < 0 ? t - 0.5f : t + 0.5f);
    return true;
}
