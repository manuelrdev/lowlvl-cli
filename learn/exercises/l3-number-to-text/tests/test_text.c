#include "lowlvl_test.h"
#include "text.h"

static const char *binary(uint8_t v) {
    static char b[9];
    memset(b, '?', sizeof b - 1);
    b[8] = 0;
    char out[9];
    memset(out, '?', sizeof out);
    to_binary(v, out);
    /* a missing zero byte shows up as a ? instead of a crash */
    memcpy(b, out, 8);
    return out[8] == 0 || memchr(out, 0, 8) ? b : "a string without its final zero";
}
static const char *hex(uint8_t v) {
    static char b[3];
    char out[3] = {'?', '?', '?'};
    to_hex(v, out);
    memcpy(b, out, 2);
    b[2] = 0;
    return memchr(out, 0, 3) ? b : "a string without its final zero";
}

int main(void) {
    CHECK_STR("5 in binary", binary(5), "00000101");
    CHECK_STR("128 in binary", binary(128), "10000000");
    CHECK_STR("255 in binary", binary(255), "11111111");
    CHECK_STR("10 in hex", hex(10), "0A");
    CHECK_STR("0 in hex", hex(0), "00");
    CHECK_STR("0xF3 in hex", hex(0xF3), "F3");
    CHECK_EQ("digit 7", hex_value('7'), 7);
    CHECK_EQ("digit B", hex_value('B'), 11);
    CHECK_EQ("digit f", hex_value('f'), 15);
    CHECK_EQ("g is not a digit", hex_value('g'), -1);
    CHECK_EQ("@ is not a digit", hex_value('@'), -1);
    CHECK_EQ(": is not a digit", hex_value(':'), -1);
    int wrong = 0;
    for (int v = 0; v < 256; v++) {
        const char *h = hex((uint8_t)v);
        wrong += hex_value(h[0]) * 16 + hex_value(h[1]) != v;
    }
    CHECK_EQ("bytes that do not survive to_hex and back", wrong, 0);
    return test_done();
}
