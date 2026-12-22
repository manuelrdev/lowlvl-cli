#include "servo.h"
#include <util/delay.h>

int main(void) {
    servo_init();
    _delay_ms(100);
    servo_write_us(1200);
    _delay_ms(100);
    servo_write_us(500);
    _delay_ms(100);
    servo_write_us(40000);
    for (;;) {}
}
