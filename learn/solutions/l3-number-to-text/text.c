#include "text.h"

void to_binary(uint8_t value, char out[9]) {
    for (int i = 0; i < 8; i++) {
        out[i] = (value >> (7 - i)) & 1 ? '1' : '0';
    }
    out[8] = 0;
}

void to_hex(uint8_t value, char out[3]) {
    static const char digits[] = "0123456789ABCDEF";
    out[0] = digits[value >> 4];
    out[1] = digits[value & 15];
    out[2] = 0;
}

int hex_value(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    return -1;
}
