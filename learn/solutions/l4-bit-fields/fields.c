#include "fields.h"

uint8_t field_get(uint8_t reg, uint8_t mask, uint8_t shift) {
    return (uint8_t)((reg & mask) >> shift);
}

uint8_t field_set(uint8_t reg, uint8_t mask, uint8_t shift, uint8_t value) {
    return (uint8_t)((reg & ~mask) | ((value << shift) & mask));
}

uint8_t make_control(bool enable, uint8_t rate, uint8_t gain, uint8_t mode) {
    uint8_t reg = 0;
    reg = field_set(reg, ENABLE_MASK, ENABLE_SHIFT, enable);
    reg = field_set(reg, RATE_MASK, RATE_SHIFT, rate);
    reg = field_set(reg, GAIN_MASK, GAIN_SHIFT, gain);
    reg = field_set(reg, MODE_MASK, MODE_SHIFT, mode);
    return reg;
}
