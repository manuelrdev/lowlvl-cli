#ifndef BME280_H
#define BME280_H
#include <stdbool.h>
#include <stdint.h>

/* Both return false if the sensor does not answer. They never wait forever. */
bool bme280_init(void);
bool bme280_read(int16_t *tenths); /* 235 is 23.5 degrees C */

#endif
