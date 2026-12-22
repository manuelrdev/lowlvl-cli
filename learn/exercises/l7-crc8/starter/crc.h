#ifndef CRC_H
#define CRC_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

uint8_t crc8(const uint8_t *data, size_t n);
bool crc8_ok(const uint8_t *data, size_t n);

#endif
