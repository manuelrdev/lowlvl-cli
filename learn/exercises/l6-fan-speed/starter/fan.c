#include "fan.h"
#include <avr/io.h>

/* ---- driver: converter */
void adc_init(void) {
    /* TODO */
}

uint16_t adc_read(void) {
    return 0; /* TODO */
}

/* ---- driver: PWM */
void pwm_init(void) {
    /* TODO */
}

void pwm_write(uint16_t value) {
    (void)value; /* TODO */
}

/* ---- logic, without registers */
uint16_t speed(uint16_t raw) {
    return raw; /* TODO */
}
