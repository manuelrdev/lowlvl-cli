#include "fan.h"

fan_state fan_step(fan_state now, int16_t tenths) {
    (void)tenths;
    return now; /* TODO */
}

bool fan_pin(fan_state now, bool button_pin) {
    (void)now;
    return button_pin; /* TODO */
}

int16_t fan_tenths(uint16_t raw) {
    return (int16_t)raw; /* TODO */
}
