#include "bytes.h"

void put_be16(uint8_t *out, uint16_t value) {
    out[0] = (uint8_t)(value >> 8);
    out[1] = (uint8_t)value;
}

uint16_t get_be16(const uint8_t *in) {
    return (uint16_t)((uint16_t)in[0] << 8 | in[1]);
}

int16_t get_le16_signed(const uint8_t *in) {
    return (int16_t)(uint16_t)((uint16_t)in[1] << 8 | in[0]);
}

uint32_t get_be24(const uint8_t *in) {
    return (uint32_t)in[0] << 16 | (uint32_t)in[1] << 8 | in[2];
}

bool parse_frame(const uint8_t *in, size_t length, reading *out) {
    if (length != 7 || in[0] != 0xA5) {
        return false;
    }
    out->id = in[1];
    out->temperature = get_le16_signed(in + 2);
    out->pressure = get_be24(in + 4);
    return true;
}
