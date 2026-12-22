#include "tick.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/atomic.h>

static volatile uint32_t count;

ISR(TIMER1_COMPA_vect) {
    count++;
}

void tick_init(void) {
    OCR1A = 249;
    TCCR1A = 0;
    TCCR1B = _BV(WGM12) | _BV(CS11) | _BV(CS10);
    TIMSK1 = _BV(OCIE1A);
    sei();
}

uint32_t tick_now(void) {
    uint32_t t;
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        t = count;
    }
    return t;
}
