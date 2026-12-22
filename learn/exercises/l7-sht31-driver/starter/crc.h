#ifndef CRC_H
#define CRC_H
#include <stddef.h>
#include <stdint.h>

static inline uint8_t crc8(const uint8_t *data, size_t n) {
    uint8_t crc = 0xFF;
    while (n--) {
        crc ^= *data++;
        for (int i = 0; i < 8; i++) crc = (uint8_t)(crc & 0x80 ? crc << 1 ^ 0x31 : crc << 1);
    }
    return crc;
}

#endif
