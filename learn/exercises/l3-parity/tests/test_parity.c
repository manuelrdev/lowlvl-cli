#include "lowlvl_test.h"
#include "parity.h"

int main(void) {
    CHECK_EQ("no bits set", even_parity(0x00), 0);
    CHECK_EQ("one bit set", even_parity(0x01), 1);
    CHECK_EQ("the highest bit counts too", even_parity(0x80), 1);
    CHECK_EQ("two bits set", even_parity(0x81), 0);
    CHECK_EQ("all eight bits set", even_parity(0xFF), 0);
    int wrong = 0;
    for (int v = 0; v < 256; v++) {
        int ones = 0;
        for (int b = 0; b < 8; b++) ones += v >> b & 1;
        wrong += even_parity((uint8_t)v) != ones % 2;
    }
    CHECK_EQ("wrong results among all 256 bytes", wrong, 0);
    return test_done();
}
