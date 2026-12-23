#include "fan.h"

fan_state fan_step(fan_state now, int16_t tenths) {
    if (tenths < -400 || tenths > 1250) return FAN_FAULT;
    if (tenths >= 300) return FAN_ON;
    if (tenths <= 270) return FAN_OFF;
    return now == FAN_OFF ? FAN_OFF : FAN_ON;
}

bool fan_pin(fan_state now, bool button_pin) {
    return now != FAN_OFF || !button_pin;
}

int16_t fan_tenths(uint16_t raw) {
    int32_t mv = (int32_t)raw * 5000 / 1024;
    return (int16_t)(mv - 500);
}
