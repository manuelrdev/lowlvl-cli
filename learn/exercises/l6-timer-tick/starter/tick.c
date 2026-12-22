#include "tick.h"
#include <avr/interrupt.h>
#include <avr/io.h>

static uint32_t count;

ISR(TIMER1_COMPA_vect) {
    /* TODO */
}

void tick_init(void) {
    /* TODO: CTC mode, prescaler, OCR1A, interrupt */
}

uint32_t tick_now(void) {
    return count; /* TODO: is this safe? */
}
