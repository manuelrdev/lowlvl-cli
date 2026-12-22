#include "fields.h"

uint8_t field_get(uint8_t reg, uint8_t mask, uint8_t shift) {
    (void)reg; (void)mask; (void)shift;
    return 0; /* TODO */
}

uint8_t field_set(uint8_t reg, uint8_t mask, uint8_t shift, uint8_t value) {
    (void)mask; (void)shift; (void)value;
    return reg; /* TODO */
}

uint8_t make_control(bool enable, uint8_t rate, uint8_t gain, uint8_t mode) {
    (void)enable; (void)rate; (void)gain; (void)mode;
    return 0; /* TODO */
}
