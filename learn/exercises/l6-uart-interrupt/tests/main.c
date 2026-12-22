#include "uart.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/delay.h>

volatile uint8_t accepted; /* read by the checker */

int main(void) {
    DDRB |= _BV(PB5) | _BV(PB4);
    uart_init();
    const char *text = "abcdefghijklmnopqrstuvwxyz01234";
    cli(); /* nothing leaves the buffer while it is filled */
    for (uint8_t i = 0; i < 40; i++) {
        uint8_t c = *text ? (uint8_t)*text : '-';
        if (!uart_write(c)) break;
        accepted++;
        if (*text) text++;
    }
    sei();
    PORTB |= _BV(PB5);
    _delay_ms(45);
    while (!uart_write('\n')) {}
    for (uint8_t i = 0;; i++) {
        PORTB ^= _BV(PB4);
        _delay_ms(1);
        uint8_t c;
        if (i % 16 == 0) {
            while (uart_read(&c)) uart_write((uint8_t)(c - 32));
        }
    }
}
