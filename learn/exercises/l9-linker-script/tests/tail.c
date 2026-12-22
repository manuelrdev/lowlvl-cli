#include <stdint.h>

/* Linked last: .data and .bss end with a single byte. */
volatile uint8_t last_data = 1;
volatile uint8_t last_zero;
