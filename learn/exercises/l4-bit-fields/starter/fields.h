#ifndef FIELDS_H
#define FIELDS_H
#include <stdbool.h>
#include <stdint.h>

#define ENABLE_MASK  0x80u
#define ENABLE_SHIFT 7
#define RATE_MASK    0x70u
#define RATE_SHIFT   4
#define GAIN_MASK    0x0Cu
#define GAIN_SHIFT   2
#define MODE_MASK    0x03u
#define MODE_SHIFT   0

uint8_t field_get(uint8_t reg, uint8_t mask, uint8_t shift);
uint8_t field_set(uint8_t reg, uint8_t mask, uint8_t shift, uint8_t value);
uint8_t make_control(bool enable, uint8_t rate, uint8_t gain, uint8_t mode);

#endif
