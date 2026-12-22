#include "light.h"

light_state next_state(light_state now, bool time_up, bool car_waiting) {
    (void)time_up;
    (void)car_waiting;
    return now; /* TODO */
}

uint8_t lamps(light_state now) {
    (void)now;
    return 0; /* TODO */
}
