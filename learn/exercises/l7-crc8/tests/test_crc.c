#include "lowlvl_test.h"
#include "crc.h"

int main(void) {
    const uint8_t sample[] = {0xBE, 0xEF, 0x92};
    CHECK_EQ("CRC of BE EF (from the datasheet)", crc8(sample, 2), 0x92);
    CHECK_EQ("CRC of the text 123456789", crc8((const uint8_t *)"123456789", 9), 0xF7);
    CHECK_EQ("CRC of no bytes is the start value", crc8(sample, 0), 0xFF);
    CHECK("BE EF 92 is accepted", crc8_ok(sample, 3));
    int missed = 0;
    for (int bit = 0; bit < 24; bit++) {
        uint8_t copy[3] = {0xBE, 0xEF, 0x92};
        copy[bit / 8] ^= (uint8_t)(1 << bit % 8);
        missed += crc8_ok(copy, 3);
    }
    CHECK_EQ("single wrong bits that were missed", missed, 0);
    return test_done();
}
