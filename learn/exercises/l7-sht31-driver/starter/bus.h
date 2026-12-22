#ifndef BUS_H
#define BUS_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* address is the 7-bit address; false means that the chip did not answer */
bool bus_write(uint8_t address, const uint8_t *data, size_t n);
bool bus_read(uint8_t address, uint8_t *data, size_t n);
void wait_ms(uint16_t ms);

#endif
