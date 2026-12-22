#include "gates.h"

uint8_t mux2(uint8_t select, uint8_t a, uint8_t b) {
    return (a & ~select & 1) | (b & select);
}

uint8_t adder_sum(uint8_t a, uint8_t b, uint8_t carry) {
    return a ^ b ^ carry;
}

uint8_t adder_carry(uint8_t a, uint8_t b, uint8_t carry) {
    return (a & b) | (carry & (a ^ b));
}

uint8_t add4(uint8_t a, uint8_t b) {
    uint8_t result = 0, carry = 0;
    for (uint8_t i = 0; i < 4; i++) {
        uint8_t x = (a >> i) & 1, y = (b >> i) & 1;
        result |= adder_sum(x, y, carry) << i;
        carry = adder_carry(x, y, carry);
    }
    return result | carry << 4;
}
