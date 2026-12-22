#include "bme280.h"
#include "i2c.h"

#define ADDRESS 0x77

static uint16_t t1;
static int16_t t2, t3;

void bme280_init(void) {
    uint8_t d[6];
    i2c_read(ADDRESS, 0x88, d, sizeof d);
    t1 = (uint16_t)((uint16_t)d[1] << 8 | d[0]);
    t2 = (int16_t)((uint16_t)d[3] << 8 | d[2]);
    t3 = (int16_t)((uint16_t)d[5] << 8 | d[4]);
    i2c_write(ADDRESS, 0xF4, 0x27);
}

int16_t bme280_centi_c(void) {
    uint8_t d[3];
    i2c_read(ADDRESS, 0xFA, d, sizeof d);
    uint32_t raw = (uint32_t)d[0] << 12 | (uint16_t)d[1] << 4 | d[2] >> 4;
    float a = (raw / 16384.0f - t1 / 1024.0f) * t2;
    float b = raw / 131072.0f - t1 / 8192.0f;
    float centi = (a + b * b * t3) * 100 / 5120;
    return (int16_t)(centi < 0 ? centi - 0.5f : centi + 0.5f);
}
