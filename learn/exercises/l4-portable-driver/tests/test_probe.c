#include "lowlvl_test.h"
#include "probe.h"

/* A chip in memory: four registers, and a wire that can be cut. */
typedef struct { uint8_t reg[4]; int fail_at; int temp_reads; } chip;

static bool chip_read(void *ctx, uint8_t reg, uint8_t *data, size_t n) {
    chip *c = ctx;
    if (c->fail_at == reg || (size_t)reg + n > sizeof c->reg) return false;
    if (reg >= 2) c->temp_reads++;
    memcpy(data, c->reg + reg, n);
    return true;
}

int main(void) {
    chip a = {{0x5A, 0xF8, 0x01, 0x90}, -1, 0}; /* 400 / 16 = 25.0 */
    chip b = {{0x5A, 0x08, 0xFF, 0x38}, -1, 0}; /* -200 / 16 = -12.5 */
    chip other = {{0x60, 0x08, 0, 0}, -1, 0};
    probe_t pa, pb, px;
    int16_t t = 999;

    CHECK_EQ("the chip is recognized", probe_init(&pa, chip_read, &a, 0), PROBE_OK);
    CHECK_EQ("a second probe with an offset", probe_init(&pb, chip_read, &b, -3), PROBE_OK);
    CHECK_EQ("another chip is refused", probe_init(&px, chip_read, &other, 0), PROBE_WRONG_CHIP);
    if (pa.read != chip_read || pb.read != chip_read) return test_done() | 1;
    CHECK_EQ("READY is found among reserved bits", probe_tenths(&pa, &t), PROBE_OK);
    CHECK_EQ("25.0 degrees", t, 250);
    CHECK_EQ("both bytes come from one read", a.temp_reads, 1);
    CHECK_EQ("the second probe answers", probe_tenths(&pb, &t), PROBE_OK);
    CHECK_EQ("-12.5 degrees and its own offset", t, -128);
    a.reg[2] = 0x7D; a.reg[3] = 0x00;
    probe_tenths(&pa, &t);
    CHECK_EQ("2000.0 degrees does not overflow", t, 20000);
    t = 999;
    a.reg[1] = 0xF7;
    CHECK_EQ("not ready is reported", probe_tenths(&pa, &t), PROBE_NOT_READY);
    a.reg[1] = 0x08; a.fail_at = 2;
    CHECK_EQ("a cut wire is reported", probe_tenths(&pa, &t), PROBE_NO_ANSWER);
    a.fail_at = 1;
    CHECK_EQ("also while reading STATUS", probe_tenths(&pa, &t), PROBE_NO_ANSWER);
    CHECK_EQ("the old value stays after an error", t, 999);
    a.fail_at = 0;
    CHECK_EQ("a missing chip is reported", probe_init(&px, chip_read, &a, 0), PROBE_NO_ANSWER);
    return test_done();
}
