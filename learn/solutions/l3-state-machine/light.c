#include "light.h"

light_state next_state(light_state now, bool time_up, bool car_waiting) {
    switch (now) {
    case RED:
        return time_up && car_waiting ? GREEN : RED;
    case GREEN:
        return time_up ? YELLOW : GREEN;
    case YELLOW:
        return time_up ? RED : YELLOW;
    default:
        return RED;
    }
}

uint8_t lamps(light_state now) {
    switch (now) {
    case GREEN:
        return 1 << 2;
    case YELLOW:
        return 1 << 1;
    case RED:
    default:
        return 1 << 0;
    }
}
