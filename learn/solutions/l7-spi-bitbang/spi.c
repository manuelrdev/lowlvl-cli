#include "spi.h"
#include "pins.h"

uint8_t spi_transfer(uint8_t out) {
    uint8_t in = 0;
    for (int i = 0; i < 8; i++) {
        pin_mosi((out >> 7) & 1);
        out = (uint8_t)(out << 1);
        pin_clock(1);
        in = (uint8_t)(in << 1 | pin_miso());
        pin_clock(0);
    }
    return in;
}

uint8_t spi_read_register(uint8_t reg) {
    pin_select(0);
    spi_transfer(reg | 0x80);
    uint8_t value = spi_transfer(0);
    pin_select(1);
    return value;
}
