#include "fan.h"
#include <avr/io.h>

/* ---- driver: converter */
void adc_init(void) {
    ADMUX = _BV(REFS0);
    ADCSRA = _BV(ADEN) | _BV(ADPS2) | _BV(ADPS1) | _BV(ADPS0);
}

uint16_t adc_read(void) {
    ADCSRA |= _BV(ADSC);
    while (ADCSRA & _BV(ADSC)) {}
    return ADC;
}

/* ---- driver: PWM */
void pwm_init(void) {
    PORTB &= ~_BV(PB1);
    DDRB |= _BV(PB1);
    ICR1 = 639;
    TCCR1A = _BV(WGM11);
    TCCR1B = _BV(WGM13) | _BV(WGM12) | _BV(CS10);
}

void pwm_write(uint16_t value) {
    if (value == 0) {
        TCCR1A &= ~_BV(COM1A1);
        PORTB &= ~_BV(PB1);
    } else {
        OCR1A = value - 1;
        TCCR1A |= _BV(COM1A1);
    }
}

/* ---- logic, without registers */
uint16_t speed(uint16_t raw) {
    if (raw < 51) return 0;
    return 128 + (uint16_t)((uint32_t)(raw - 51) * 512 / 972);
}
