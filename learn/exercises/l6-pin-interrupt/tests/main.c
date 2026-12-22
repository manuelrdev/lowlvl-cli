#include "pulses.h"
#include <util/delay.h>

volatile uint16_t total, last; /* read by the checker */

int main(void) {
    pulses_init();
    for (;;) {
        _delay_ms(50); /* busy with something else */
        last = pulses_take();
        total += last;
    }
}
