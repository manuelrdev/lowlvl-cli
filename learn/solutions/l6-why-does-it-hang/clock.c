#include "clock.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/atomic.h>

static volatile uint32_t ms_count;

ISR(TIMER1_COMPA_vect) {
    ms_count++;
}

void clock_init(void) {
    OCR1A = 249;
    TCCR1A = 0;
    TCCR1B = _BV(WGM12) | _BV(CS11) | _BV(CS10); /* CTC, 16 MHz / 64 */
    TIMSK1 = _BV(OCIE1A);
    sei();
}

uint32_t clock_ms(void) {
    uint32_t t;
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        t = ms_count;
    }
    return t;
}

void wait_ms(uint32_t ms) {
    uint32_t start = clock_ms();
    while (clock_ms() - start < ms) {}
}
