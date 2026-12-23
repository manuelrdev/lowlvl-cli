#include "fan.h"

volatile uint16_t s50 = 9, s51, s537, s1023; /* read by the checker */

int main(void) {
    s50 = speed(50);
    s51 = speed(51);
    s537 = speed(537);
    s1023 = speed(1023);
    adc_init();
    pwm_init();
    for (;;) {
        pwm_write(speed(adc_read()));
    }
}
