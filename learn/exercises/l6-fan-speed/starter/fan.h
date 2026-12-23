#ifndef FAN_H
#define FAN_H
#include <stdint.h>

void adc_init(void);
uint16_t adc_read(void);        /* 0 to 1023 */

void pwm_init(void);
void pwm_write(uint16_t value); /* 0 to 640 */

uint16_t speed(uint16_t raw);   /* knob to PWM value */

#endif
