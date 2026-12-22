#include "lowlvl_test.h"
#include "fields.h"

int main(void) {
    CHECK_EQ("RATE in 0xD6", field_get(0xD6, RATE_MASK, RATE_SHIFT), 5);
    CHECK_EQ("GAIN in 0xD6", field_get(0xD6, GAIN_MASK, GAIN_SHIFT), 1);
    CHECK_EQ("ENABLE in 0xD6", field_get(0xD6, ENABLE_MASK, ENABLE_SHIFT), 1);
    CHECK_EQ("RATE = 2 in 0xFF", field_set(0xFF, RATE_MASK, RATE_SHIFT, 2), 0xAF);
    CHECK_EQ("GAIN = 3 in 0x00", field_set(0x00, GAIN_MASK, GAIN_SHIFT, 3), 0x0C);
    CHECK_EQ("GAIN = 0 in 0xFF", field_set(0xFF, GAIN_MASK, GAIN_SHIFT, 0), 0xF3);
    CHECK_EQ("MODE = 7 does not spill into GAIN", field_set(0x00, MODE_MASK, MODE_SHIFT, 7), 0x03);
    CHECK_EQ("enabled, rate 5, gain 1, mode 2", make_control(true, 5, 1, 2), 0xD6);
    CHECK_EQ("disabled, rate 1, gain 2, mode 0", make_control(false, 1, 2, 0), 0x18);
    return test_done();
}
