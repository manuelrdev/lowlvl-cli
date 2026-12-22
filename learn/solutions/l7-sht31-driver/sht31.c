#include "sht31.h"
#include "bus.h"
#include "crc.h"

#define ADDRESS 0x44

sht31_status sht31_read(sht31_reading *out) {
    static const uint8_t measure[] = {0x24, 0x00};
    uint8_t d[6];
    if (!bus_write(ADDRESS, measure, sizeof measure)) {
        return SHT31_NO_ANSWER;
    }
    wait_ms(15);
    if (!bus_read(ADDRESS, d, sizeof d)) {
        return SHT31_NO_ANSWER;
    }
    if (crc8(d, 2) != d[2] || crc8(d + 3, 2) != d[5]) {
        return SHT31_BAD_CRC;
    }
    uint16_t st = (uint16_t)(d[0] << 8 | d[1]);
    uint16_t srh = (uint16_t)(d[3] << 8 | d[4]);
    out->centi_c = (int16_t)((17500 * (int32_t)st + 32767) / 65535 - 4500);
    out->centi_percent = (uint16_t)((10000 * (uint32_t)srh + 32767) / 65535);
    return SHT31_OK;
}
