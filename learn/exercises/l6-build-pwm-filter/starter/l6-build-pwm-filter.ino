// D9 = OC1A: R2 and C1 make a voltage out of the PWM signal.
// D10 = OC1B: R1 and D1.
#include <util/delay.h>

// TODO: Timer 1, fast PWM with ICR1 as TOP, no prescaler, 10 kHz on both pins.
//       The Arduino core has already set up Timer 1 for itself: write whole
//       registers, do not only add bits.
void pwm_begin(void) {
}

// TODO: the duty cycle of both channels, 0 to 100 percent.
void pwm_duty(uint8_t percent) {
}

void setup() {
  pwm_begin();
  pwm_duty(25);
  _delay_ms(1000);
  pwm_duty(75);
}

void loop() {}
