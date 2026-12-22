#include "convert.h"

uint16_t adc_to_mv(uint16_t raw) {
    return (uint16_t)(((uint32_t)raw * 5000 + 511) / 1023);
}

int16_t mv_to_decidegrees(uint16_t mv) {
    return (int16_t)mv - 500;
}

uint8_t adc_to_percent(uint16_t raw) {
    return (uint8_t)((uint32_t)raw * 100 / 1023);
}
