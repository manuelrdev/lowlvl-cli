#include "lowlvl_test.h"
#include "cpu.h"

static cpu c;

/* one instruction at address 64, with x1 = 100, x2 = 7 */
static bool one(uint32_t instruction) {
    memset(&c, 0, sizeof c);
    c.x[1] = 100;
    c.x[2] = 7;
    c.pc = 64;
    store_word(&c, 64, instruction);
    store_word(&c, 96, 0xCAFE1234);
    return cpu_step(&c);
}

int main(void) {
    CHECK("addi is known", one(0x01408193)); /* addi x3, x1, 20 */
    CHECK_EQ("addi x3, x1, 20", c.x[3], 120);
    CHECK_EQ("pc after it", c.pc, 68);
    one(0xFFF08193); /* addi x3, x1, -1 */
    CHECK_EQ("addi x3, x1, -1", c.x[3], 99);
    one(0x002081B3); /* add x3, x1, x2 */
    CHECK_EQ("add x3, x1, x2", c.x[3], 107);
    one(0x402081B3); /* sub x3, x1, x2 */
    CHECK_EQ("sub x3, x1, x2", c.x[3], 93);
    one(0xFFC0A183); /* lw x3, -4(x1) */
    CHECK_EQ("lw x3, -4(x1)", c.x[3], 0xCAFE1234u);
    one(0x0220A623); /* sw x2, 44(x1) */
    CHECK_EQ("sw x2, 44(x1)", load_word(&c, 144), 7);
    one(0xFE20AE23); /* sw x2, -4(x1) */
    CHECK_EQ("sw x2, -4(x1)", load_word(&c, 96), 7);
    one(0x00208863); /* beq x1, x2, +16 */
    CHECK_EQ("beq with different values goes on", c.pc, 68);
    one(0x00108863); /* beq x1, x1, +16 */
    CHECK_EQ("beq with equal values, +16", c.pc, 80);
    one(0xFE1088E3); /* beq x1, x1, -16 */
    CHECK_EQ("beq with equal values, -16", c.pc, 48);
    one(0x00108013); /* addi x0, x1, 1 */
    CHECK_EQ("x0 stays 0", c.x[0], 0);
    CHECK("an unknown instruction returns false", !one(0x022081B3)); /* mul */
    CHECK("and changes nothing", c.pc == 64 && c.x[3] == 0);

    /* 1 + 2 + ... + 10, stored at address 200 */
    static const uint32_t program[] = {
        0x00A00093, /*       addi x1, x0, 10  */
        0x00000113, /*       addi x2, x0, 0   */
        0x00008863, /* loop: beq  x1, x0, end */
        0x00110133, /*       add  x2, x2, x1  */
        0xFFF08093, /*       addi x1, x1, -1  */
        0xFE000AE3, /*       beq  x0, x0, loop */
        0x0C202423, /* end:  sw   x2, 200(x0) */
    };
    memset(&c, 0, sizeof c);
    for (uint32_t i = 0; i < sizeof program / 4; i++) store_word(&c, 4 * i, program[i]);
    int steps = 0;
    while (steps < 200 && cpu_step(&c)) steps++;
    CHECK_EQ("a program that adds 1 to 10", load_word(&c, 200), 55);
    CHECK_EQ("instructions it took", steps, 44);
    return test_done();
}
