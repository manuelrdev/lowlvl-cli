#ifndef BYTES_H
#define BYTES_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint8_t id;
    int16_t temperature;
    uint32_t pressure;
} reading;

void put_be16(uint8_t *out, uint16_t value);
uint16_t get_be16(const uint8_t *in);
int16_t get_le16_signed(const uint8_t *in);
uint32_t get_be24(const uint8_t *in);
bool parse_frame(const uint8_t *in, size_t length, reading *out);

#endif
