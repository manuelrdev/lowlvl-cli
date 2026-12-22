#include "lowlvl_test.h"
#include "spi_guard.hpp"
#include <type_traits>

static int level[20], writes;
void pin_write(uint8_t pin, Level l) {
    if (pin < 20) level[pin] = static_cast<int>(l);
    writes++;
}

static int transfer(bool fail) {
    Select chip(10);
    if (level[10] != 0) return -1;
    if (fail) return 1;
    return 0;
}

template <uint32_t N> struct Constant { static constexpr uint32_t value = N; };

int main() {
    level[10] = 1;
    CHECK_EQ("the pin is low inside the block", transfer(false), 0);
    CHECK_EQ("the pin is high afterwards", level[10], 1);
    transfer(true);
    CHECK_EQ("the pin is high after an early return", level[10], 1);
    CHECK_EQ("pin writes in two transfers", writes, 4);
    CHECK("Select cannot be copied", !std::is_copy_constructible<Select>::value);
    CHECK("Select cannot be assigned", !std::is_copy_assignable<Select>::value);
    CHECK_EQ("Level::Low", static_cast<int>(Level::Low), 0);
    CHECK_EQ("Level::High", static_cast<int>(Level::High), 1);
    CHECK_EQ("16 MHz, 9600 baud, at compile time", (Constant<baud_divider(16000000, 9600)>::value), 103);
    CHECK_EQ("16 MHz, 115200 baud", baud_divider(16000000, 115200), 8);
    CHECK_EQ("16 MHz, 57600 baud", baud_divider(16000000, 57600), 16);
    return test_done();
}
