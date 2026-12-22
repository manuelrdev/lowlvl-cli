#ifndef BME280_H
#define BME280_H
#include <stdint.h>

void bme280_init(void);
int16_t bme280_centi_c(void); /* 2350 is 23.50 degrees C */

#endif
