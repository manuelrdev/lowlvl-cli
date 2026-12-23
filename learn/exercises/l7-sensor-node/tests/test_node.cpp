#include "lowlvl_test.h"
#include "node.hpp"

struct Chip { uint8_t frame[6]; bool present; int bad; int reads; bool started; };
static Chip chips[2];

static Chip *find(uint8_t address) {
    if (address != 0x44 && address != 0x45) return nullptr;
    Chip *c = &chips[address - 0x44];
    return c->present ? c : nullptr;
}
static bool bus_write(void *, uint8_t address, const uint8_t *d, size_t n) {
    Chip *c = find(address);
    if (!c) return false;
    c->started = n == 2 && d[0] == 0x24 && d[1] == 0x00;
    return true;
}
static bool bus_read(void *, uint8_t address, uint8_t *d, size_t n) {
    Chip *c = find(address);
    if (!c || !c->started || n != 6) return false;
    c->started = false;
    c->reads++;
    memcpy(d, c->frame, 6);
    if (c->bad > 0) { c->bad--; d[1] ^= 0x10; }
    return true;
}
/* The checker's own CRC, so that a wrong crc8() cannot confirm itself. */
static uint8_t check(uint8_t a, uint8_t b) {
    uint8_t c = 0xFF;
    const uint8_t both[2] = {a, b};
    for (uint8_t v : both) { c ^= v; for (int i = 0; i < 8; i++) c = (uint8_t)(c & 0x80 ? (c << 1) ^ 0x31 : c << 1); }
    return c;
}
static void fill(Chip &c, uint16_t t, uint16_t h) {
    const uint8_t th = (uint8_t)(t >> 8), tl = (uint8_t)t, hh = (uint8_t)(h >> 8), hl = (uint8_t)h;
    const uint8_t f[6] = {th, tl, check(th, tl), hh, hl, check(hh, hl)};
    memcpy(c.frame, f, 6);
    c.present = true; c.bad = 0; c.reads = 0; c.started = false;
}

static constexpr uint8_t beef[2] = {0xBE, 0xEF};
template <uint8_t V> struct Constant { static constexpr int value = V; };

int main() {
    static const Bus bus = {bus_write, bus_read, nullptr};
    const Sht31 sensors[2] = {Sht31(bus, 0x44), Sht31(bus, 0x45)};
    Reading r = {999, 99};
    CHECK_EQ("crc8 of BE EF, at compile time", (Constant<crc8(beef, 2)>::value), 0x92);
    fill(chips[0], 0x6666, 0x8000);
    fill(chips[1], 0x7333, 0xFFFF);
    CHECK("the first sensor answers", sensors[0].read(r) == Status::Ok);
    CHECK_EQ("25.0 degrees", r.tenths, 250);
    CHECK_EQ("50 % humidity", r.percent, 50);
    CHECK("the second sensor has its own address", sensors[1].read(r) == Status::Ok);
    CHECK_EQ("33.7 degrees", r.tenths, 337);
    CHECK_EQ("100 % humidity", r.percent, 100);
    chips[0].bad = 1; chips[0].reads = 0;
    CHECK("one damaged frame is read again", sensors[0].read(r) == Status::Ok && r.tenths == 250);
    CHECK_EQ("with exactly two reads", chips[0].reads, 2);
    chips[0].bad = 9; chips[0].reads = 0; r = {999, 99};
    CHECK("two damaged frames are an error", sensors[0].read(r) == Status::BadCrc);
    CHECK_EQ("it does not try forever", chips[0].reads, 2);
    CHECK("a failed read leaves the old values", r.tenths == 999 && r.percent == 99);
    fill(chips[0], 0x6666, 0x8000);
    chips[0].frame[5] ^= 1;
    CHECK("the humidity has a CRC too", sensors[0].read(r) == Status::BadCrc);
    fill(chips[0], 0x6666, 0x8000);
    int16_t mean = 0;
    CHECK("mean of both", mean_tenths(sensors, 2, mean) == Status::Ok);
    CHECK_EQ("(25.0 + 33.7) / 2", mean, 293);
    chips[0].present = false;
    CHECK("a missing sensor is reported", sensors[0].read(r) == Status::NoAnswer);
    CHECK("the mean goes on without it", mean_tenths(sensors, 2, mean) == Status::Ok && mean == 337);
    chips[1].present = false; mean = 77;
    CHECK("no sensor at all is an error", mean_tenths(sensors, 2, mean) == Status::NoAnswer && mean == 77);
    CHECK("a sensor object holds no more than a pointer and an address", sizeof(Sht31) <= 2 * sizeof(void *));
    return test_done();
}
