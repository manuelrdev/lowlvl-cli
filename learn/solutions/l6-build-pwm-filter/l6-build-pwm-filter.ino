// D9 = OC1A: R2 and C1 make a voltage out of the PWM signal.
// D10 = OC1B: R1 and D1.
#include <util/delay.h>

// 16 MHz / 10 kHz = 1600 counts, from 0 to 1599
const uint16_t TOP = F_CPU / 10000UL - 1;

void pwm_begin(void) {
  DDRB |= _BV(PB1) | _BV(PB2);
  ICR1 = TOP;
  // both channels: high from 0 to the match. Mode 14: fast PWM up to ICR1.
  TCCR1A = _BV(COM1A1) | _BV(COM1B1) | _BV(WGM11);
  TCCR1B = _BV(WGM13) | _BV(WGM12) | _BV(CS10);
}

void pwm_duty(uint8_t percent) {
  const uint16_t counts = (uint32_t)(TOP + 1) * percent / 100;
  OCR1A = counts ? counts - 1 : 0;
  OCR1B = OCR1A;
}

void setup() {
  pwm_begin();
  pwm_duty(25);
  _delay_ms(1000);
  pwm_duty(75);
}

void loop() {}
