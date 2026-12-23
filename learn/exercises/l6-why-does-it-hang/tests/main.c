#include "clock.h"
#include <avr/io.h>

int main(void) {
    DDRB |= _BV(PB5);
    clock_init();
    for (;;) {
        wait_ms(10);
        PINB = _BV(PB5); /* toggles the pin */
    }
}
