// SPDX-License-Identifier: Apache-2.0
// Feeds a 120 ms watchdog for 200 ms, hangs, and reports the reset.
#include <avr/io.h>
#include <avr/wdt.h>
#include <util/delay.h>
static uint8_t boots __attribute__((section(".noinit")));
static void str(const char *s) { while (*s) { while (!(UCSR0A & _BV(UDRE0))) {} UDR0 = *s++; } }
int main(void) {
    uint8_t why = MCUSR;
    MCUSR = 0;
    wdt_disable();
    UBRR0 = 1; UCSR0B = _BV(TXEN0);
    if (why & _BV(WDRF)) {
        char n[] = "0\n";
        n[0] += ++boots;
        str("watchdog "); str(n);
        for (;;) {}
    }
    boots = 0;
    str("power-on\n");
    wdt_enable(WDTO_120MS);
    for (uint8_t i = 0; i < 20; i++) { _delay_ms(10); wdt_reset(); }
    str("hang\n");
    for (;;) {}
}
