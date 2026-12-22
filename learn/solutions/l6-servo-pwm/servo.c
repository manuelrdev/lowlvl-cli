#include "servo.h"
#include <avr/io.h>

void servo_init(void) {
    DDRB |= _BV(PB1);
    ICR1 = 39999;
    servo_write_us(1500);
    TCCR1A = _BV(COM1A1) | _BV(WGM11);
    TCCR1B = _BV(WGM13) | _BV(WGM12) | _BV(CS11);
}

void servo_write_us(uint16_t us) {
    if (us < 1000) us = 1000;
    if (us > 2000) us = 2000;
    OCR1A = us * 2 - 1;
}
