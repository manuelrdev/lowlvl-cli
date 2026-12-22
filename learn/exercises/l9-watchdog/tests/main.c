#include "health.h"
#include <avr/io.h>
#include <util/delay.h>

static void text(const char *s) {
    while (*s) {
        while (!(UCSR0A & _BV(UDRE0))) {}
        UDR0 = (uint8_t)*s++;
    }
}

int main(void) {
    bool by_watchdog = health_boot();
    UBRR0 = 8; /* 115200 baud */
    UCSR0B = _BV(TXEN0) | _BV(RXEN0);
    _delay_ms(100); /* a slow start, longer than the shortest watchdog time */
    text(by_watchdog ? "watchdog\n" : "start\n");
    health_start();
    bool third = true;
    for (uint8_t i = 0;; i++) {
        _delay_ms(10);
        health_report(0);
        if (i % 2 == 0) health_report(1);
        if (third && i % 8 == 0) health_report(2);
        if (UCSR0A & _BV(RXC0) && UDR0 == 'x') third = false;
        health_check();
    }
}
