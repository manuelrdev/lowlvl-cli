#include "control.h"

void control_step(control *c, bool measured, int16_t temperature) {
    if (!measured || temperature < -400 || temperature > 850) {
        if (c->misses < 3) {
            c->misses++;
        }
        if (c->misses == 3) {
            c->fault = true;
            c->heater = false;
        }
        return;
    }
    c->misses = 0;
    c->fault = false;
    c->temperature = temperature;
    if (temperature <= c->setpoint - 5) {
        c->heater = true;
    } else if (temperature >= c->setpoint + 5) {
        c->heater = false;
    }
}
