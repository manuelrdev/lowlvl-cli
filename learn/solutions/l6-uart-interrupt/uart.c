#include "uart.h"
#include "ring.h"
#include <avr/interrupt.h>
#include <avr/io.h>
#include <util/atomic.h>

static ring rx, tx;

ISR(USART_RX_vect) {
    ring_put(&rx, UDR0);
}

ISR(USART_UDRE_vect) {
    uint8_t byte;
    if (ring_get(&tx, &byte)) {
        UDR0 = byte;
    } else {
        UCSR0B &= ~_BV(UDRIE0);
    }
}

void uart_init(void) {
    UBRR0 = 103;
    UCSR0C = _BV(UCSZ01) | _BV(UCSZ00);
    UCSR0B = _BV(RXEN0) | _BV(TXEN0) | _BV(RXCIE0);
    sei();
}

bool uart_write(uint8_t byte) {
    bool ok = ring_put(&tx, byte);
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        UCSR0B |= _BV(UDRIE0);
    }
    return ok;
}

bool uart_read(uint8_t *byte) {
    return ring_get(&rx, byte);
}
