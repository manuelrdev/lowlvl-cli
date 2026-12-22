#ifndef LIGHT_H
#define LIGHT_H
#include <stdbool.h>
#include <stdint.h>

typedef enum { RED, GREEN, YELLOW } light_state;

light_state next_state(light_state now, bool time_up, bool car_waiting);
uint8_t lamps(light_state now); /* bit 0 red, bit 1 yellow, bit 2 green */

#endif
