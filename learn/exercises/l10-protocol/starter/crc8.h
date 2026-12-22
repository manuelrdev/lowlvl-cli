#ifndef CRC8_H
#define CRC8_H
#include <stdint.h>

/* The CRC-8 of Level 7: polynomial 0x31, start value 0xFF. */
static inline uint8_t crc8(const uint8_t *data, uint8_t n) {
    uint8_t crc = 0xFF;
    while (n--) {
        crc ^= *data++;
        for (uint8_t i = 0; i < 8; i++) {
            crc = (uint8_t)(crc & 0x80 ? crc << 1 ^ 0x31 : crc << 1);
        }
    }
    return crc;
}

#endif
