#ifndef CONVERT_H
#define CONVERT_H
#include <stdint.h>

uint16_t adc_to_mv(uint16_t raw);          /* 0..1023 -> 0..5000 */
int16_t mv_to_decidegrees(uint16_t mv);    /* 750 -> 250 (25.0 C) */
uint8_t adc_to_percent(uint16_t raw);      /* 0..1023 -> 0..100 */

#endif
