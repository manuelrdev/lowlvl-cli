#ifndef CONTROL_H
#define CONTROL_H
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int16_t setpoint;    /* tenths of a degree */
    int16_t temperature; /* the last good value */
    bool heater;
    bool fault;
    uint8_t misses;      /* bad measurements in a row */
} control;

void control_step(control *c, bool measured, int16_t temperature);

#endif
