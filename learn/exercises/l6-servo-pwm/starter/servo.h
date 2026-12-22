#ifndef SERVO_H
#define SERVO_H
#include <stdint.h>

void servo_init(void);
void servo_write_us(uint16_t us);

#endif
