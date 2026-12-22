#include "tick.h"
#include <avr/io.h>

volatile uint16_t jumps; /* read by the checker */

int main(void) {
    DDRB |= _BV(PB5);
    tick_init();
    uint32_t last = tick_now(), next = last + 10;
    for (;;) {
        uint32_t t = tick_now();
        if (t - last > 5) {
            jumps++;
        }
        last = t;
        if ((int32_t)(t - next) >= 0) {
            PORTB ^= _BV(PB5);
            next += 10;
        }
    }
}
