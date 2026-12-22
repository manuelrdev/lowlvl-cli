#include "bytes.h"

void put_be16(uint8_t *out, uint16_t value) {
    (void)out; (void)value; /* TODO */
}

uint16_t get_be16(const uint8_t *in) {
    (void)in;
    return 0; /* TODO */
}

int16_t get_le16_signed(const uint8_t *in) {
    (void)in;
    return 0; /* TODO */
}

uint32_t get_be24(const uint8_t *in) {
    (void)in;
    return 0; /* TODO */
}

bool parse_frame(const uint8_t *in, size_t length, reading *out) {
    (void)in; (void)length; (void)out;
    return false; /* TODO */
}
