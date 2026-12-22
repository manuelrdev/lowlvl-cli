#include "lowlvl_test.h"
#include "uart.h"
#include <stdlib.h>

static uint8_t wave[4000];
static size_t len;
static void bits(int level, int samples) {
    while (samples--) wave[len++] = (uint8_t)level;
}
static void frame(int byte, int stop) {
    bits(0, 8);
    for (int k = 0; k < 8; k++) bits(byte >> k & 1, 8);
    bits(stop, 8);
}
/* decodes a copy with exactly len samples, so that reading past it is found */
static int decode(size_t *pos) {
    uint8_t *s = malloc(len ? len : 1);
    memcpy(s, wave, len);
    int r = uart_decode(s, len, pos);
    free(s);
    return r;
}

int main(void) {
    size_t pos = 0;
    bits(1, 20);
    CHECK_EQ("a quiet line", decode(&pos), UART_NONE);
    frame('A', 1);
    frame(0x00, 1);
    frame(0xFF, 1);
    bits(1, 13);
    frame(0x8E, 1);
    pos = 0;
    CHECK_EQ("first byte, 'A'", decode(&pos), 'A');
    CHECK_EQ("0x00 without a gap", decode(&pos), 0);
    CHECK_EQ("0xFF without a gap", decode(&pos), 0xFF);
    CHECK_EQ("0x8E after a pause", decode(&pos), 0x8E);
    CHECK_EQ("nothing after the last frame", decode(&pos), UART_NONE);

    len = 0; pos = 0;
    bits(1, 10); bits(0, 2); bits(1, 9);
    frame(0x35, 1);
    CHECK_EQ("a disturbance of 2 samples is skipped", decode(&pos), 0x35);

    len = 0; pos = 0;
    frame(0x55, 0);
    bits(1, 8);
    frame(0x66, 1);
    CHECK_EQ("a missing stop bit", decode(&pos), UART_FRAMING);

    len = 0; pos = 0;
    bits(1, 5); frame(0x12, 1); len -= 20;
    CHECK_EQ("a recording that ends inside a frame", decode(&pos), UART_NONE);
    return test_done();
}
