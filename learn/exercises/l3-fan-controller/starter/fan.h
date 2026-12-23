#ifndef FAN_H
#define FAN_H
#include <stdbool.h>
#include <stdint.h>

typedef enum { FAN_OFF, FAN_ON, FAN_FAULT } fan_state;

/* One temperature reading in tenths of a degree; returns the new state. */
fan_state fan_step(fan_state now, int16_t tenths);

/* Level of the pin that drives the MOSFET: true switches the fan on.
 * button_pin is the raw level of a button to ground with a pull-up. */
bool fan_pin(fan_state now, bool button_pin);

/* 10-bit reading of a sensor with 10 mV per degree and 500 mV at 0 degrees,
 * reference 5000 mV; result in tenths of a degree, rounded down to 0.1. */
int16_t fan_tenths(uint16_t raw);

#endif
