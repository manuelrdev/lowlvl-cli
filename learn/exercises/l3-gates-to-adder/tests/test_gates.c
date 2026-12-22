#include "lowlvl_test.h"
#include "gates.h"

int main(void) {
    int bad_mux = 0, bad_sum = 0, bad_carry = 0, bad_add = 0;
    for (int i = 0; i < 8; i++) {
        uint8_t a = i & 1, b = i >> 1 & 1, c = i >> 2 & 1;
        bad_mux += mux2(c, a, b) != (c ? b : a);
        bad_sum += adder_sum(a, b, c) != (a + b + c) % 2;
        bad_carry += adder_carry(a, b, c) != (a + b + c) / 2;
    }
    CHECK_EQ("mux2: wrong rows in the truth table", bad_mux, 0);
    CHECK_EQ("adder_sum: wrong rows in the truth table", bad_sum, 0);
    CHECK_EQ("adder_carry: wrong rows in the truth table", bad_carry, 0);
    CHECK_EQ("5 + 6", add4(5, 6), 11);
    CHECK_EQ("15 + 1 carries into bit 4", add4(15, 1), 16);
    for (int a = 0; a < 16; a++)
        for (int b = 0; b < 16; b++) bad_add += add4((uint8_t)a, (uint8_t)b) != a + b;
    CHECK_EQ("add4: wrong results among all 256 sums", bad_add, 0);
    return test_done();
}
