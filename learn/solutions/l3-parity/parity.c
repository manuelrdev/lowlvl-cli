#include "parity.h"

uint8_t even_parity(uint8_t data) {
    uint8_t p = 0;
    while (data) {
        p ^= data & 1;
        data >>= 1;
    }
    return p;
}
