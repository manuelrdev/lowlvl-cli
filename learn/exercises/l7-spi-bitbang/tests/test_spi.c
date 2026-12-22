#include "lowlvl_test.h"
#include "pins.h"
#include "spi.h"

/* A chip with 128 registers in SPI mode 0. */
static uint8_t cs = 1, clk, mosi, shift_in, shift_out, reg, command;
static int clocks, bad_edges, selects;
static uint8_t value_of(uint8_t r) { return (uint8_t)(r * 5 + 3); }

void pin_select(uint8_t level) {
    if (cs && !level) { selects++; clocks = 0; shift_in = 0; shift_out = 0xFF; bad_edges += clk; }
    cs = level;
}
void pin_mosi(uint8_t level) {
    if (!cs && clk && level != mosi) bad_edges++; /* changed while the clock is high */
    mosi = level;
}
uint8_t pin_miso(void) { return cs ? 1 : shift_out >> 7; }
void pin_clock(uint8_t level) {
    if (cs || level == clk) { clk = level; return; }
    clk = level;
    if (level) {
        shift_in = (uint8_t)(shift_in << 1 | mosi);
        clocks++;
    } else {
        shift_out = (uint8_t)(shift_out << 1);
        if (clocks == 8) {
            command = shift_in;
            reg = shift_in & 0x7F;
            shift_out = command & 0x80 ? value_of(reg) : 0xFF;
        }
    }
}

int main(void) {
    cs = 1;
    pin_select(0);
    CHECK_EQ("the idle chip answers 0xFF", spi_transfer(0xD0), 0xFF);
    CHECK_EQ("the chip received 0xD0", command, 0xD0);
    CHECK_EQ("clock pulses for one byte", clocks, 8);
    CHECK_EQ("the second byte is register 0x50", spi_transfer(0), value_of(0x50));
    CHECK_EQ("the clock rests at 0", clk, 0);
    pin_select(1);
    selects = 0;
    CHECK_EQ("spi_read_register(0x12)", spi_read_register(0x12), value_of(0x12));
    CHECK_EQ("the chip is released afterwards", cs, 1);
    int wrong = 0;
    for (int r = 0; r < 128; r++) wrong += spi_read_register((uint8_t)r) != value_of((uint8_t)r);
    CHECK_EQ("wrong values among all 128 registers", wrong, 0);
    CHECK_EQ("the chip was selected once for each read", selects, 129);
    CHECK_EQ("changes of MOSI while the clock is 1", bad_edges, 0);
    return test_done();
}
