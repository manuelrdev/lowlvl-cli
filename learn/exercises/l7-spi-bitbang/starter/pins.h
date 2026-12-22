#ifndef PINS_H
#define PINS_H
#include <stdint.h>

void pin_select(uint8_t level); /* chip select, 0 = selected */
void pin_clock(uint8_t level);
void pin_mosi(uint8_t level);
uint8_t pin_miso(void);

#endif
