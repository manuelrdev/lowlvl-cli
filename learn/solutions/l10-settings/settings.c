#include "settings.h"
#include "crc8.h"

/* A slot: number, setpoint low byte, setpoint high byte, CRC of these three. */

static bool read_slot(uint8_t slot, uint8_t d[4]) {
    for (uint8_t i = 0; i < 4; i++) {
        d[i] = storage_read((uint8_t)(slot * 4 + i));
    }
    return crc8(d, 3) == d[3];
}

/* The slot with the newest valid setting in d, or -1. */
static int8_t newest(uint8_t d[4]) {
    uint8_t a[4], b[4];
    bool a_ok = read_slot(0, a), b_ok = read_slot(1, b);
    if (!a_ok && !b_ok) {
        return -1;
    }
    bool use_b = b_ok && (!a_ok || (int8_t)(uint8_t)(b[0] - a[0]) > 0);
    for (uint8_t i = 0; i < 4; i++) {
        d[i] = use_b ? b[i] : a[i];
    }
    return use_b;
}

static int16_t value(const uint8_t d[4]) {
    return (int16_t)(uint16_t)((uint16_t)d[2] << 8 | d[1]);
}

bool settings_load(int16_t *setpoint) {
    uint8_t d[4];
    if (newest(d) < 0) {
        return false;
    }
    *setpoint = value(d);
    return true;
}

void settings_save(int16_t setpoint) {
    uint8_t d[4] = {0};
    int8_t slot = newest(d);
    if (slot >= 0 && value(d) == setpoint) {
        return;
    }
    slot = slot == 0; /* the other slot, or 0 if there is none yet */
    d[0]++;
    d[1] = (uint8_t)setpoint;
    d[2] = (uint8_t)((uint16_t)setpoint >> 8);
    d[3] = crc8(d, 3);
    for (uint8_t i = 0; i < 4; i++) {
        storage_write((uint8_t)(slot * 4 + i), d[i]);
    }
}
