#ifndef SHT31_H
#define SHT31_H
#include <stdint.h>

typedef enum { SHT31_OK, SHT31_NO_ANSWER, SHT31_BAD_CRC } sht31_status;

typedef struct {
    int16_t centi_c;        /* 2350 is 23.50 degrees C */
    uint16_t centi_percent; /* 4025 is 40.25 % */
} sht31_reading;

sht31_status sht31_read(sht31_reading *out);

#endif
