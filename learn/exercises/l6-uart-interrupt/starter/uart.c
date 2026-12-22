#include "uart.h"
#include "ring.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/atomic.h>

/* TODO: two buffers and two interrupt handlers */

void uart_init(void) {
    /* TODO */
}

bool uart_write(uint8_t byte) {
    (void)byte;
    return false; /* TODO */
}

bool uart_read(uint8_t *byte) {
    (void)byte;
    return false; /* TODO */
}
