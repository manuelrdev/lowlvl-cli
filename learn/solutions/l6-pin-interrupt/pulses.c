#include "pulses.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/atomic.h>

static volatile uint16_t pulses;

ISR(INT0_vect) {
    pulses++;
}

void pulses_init(void) {
    DDRD &= ~_BV(PD2);
    PORTD |= _BV(PD2);
    EICRA = _BV(ISC01);
    EIFR = _BV(INTF0);
    EIMSK = _BV(INT0);
    sei();
}

uint16_t pulses_take(void) {
    uint16_t n;
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        n = pulses;
        pulses = 0;
    }
    return n;
}
