#include "convert.h"

uint16_t adc_to_mv(uint16_t raw) {
    return raw / 1023 * 5000; /* TODO: why is this almost always 0? */
}

int16_t mv_to_decidegrees(uint16_t mv) {
    (void)mv;
    return 0; /* TODO */
}

uint8_t adc_to_percent(uint16_t raw) {
    (void)raw;
    return 0; /* TODO */
}
