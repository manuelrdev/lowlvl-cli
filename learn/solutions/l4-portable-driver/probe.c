#include "probe.h"

enum { REG_ID = 0x00, REG_STATUS = 0x01, REG_TEMP = 0x02 };
#define CHIP_ID 0x5A
#define STATUS_READY (1u << 3)

probe_status probe_init(probe_t *p, probe_read_fn read, void *ctx, int16_t offset) {
    uint8_t id;
    p->read = read;
    p->ctx = ctx;
    p->offset = offset;
    if (!p->read(p->ctx, REG_ID, &id, 1)) return PROBE_NO_ANSWER;
    return id == CHIP_ID ? PROBE_OK : PROBE_WRONG_CHIP;
}

probe_status probe_tenths(const probe_t *p, int16_t *tenths) {
    uint8_t status, b[2];
    if (!p->read(p->ctx, REG_STATUS, &status, 1)) return PROBE_NO_ANSWER;
    if (!(status & STATUS_READY)) return PROBE_NOT_READY;
    if (!p->read(p->ctx, REG_TEMP, b, sizeof b)) return PROBE_NO_ANSWER;
    int16_t raw = (int16_t)(uint16_t)((b[0] << 8) | b[1]);
    *tenths = (int16_t)((int32_t)raw * 10 / 16 + p->offset);
    return PROBE_OK;
}
