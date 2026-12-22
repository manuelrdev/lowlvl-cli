#include "lowlvl_test.h"
#include "pin.hpp"

volatile uint8_t mock_io[MOCK_IO_SIZE];

int main() {
    using Led = Pin<5>;
    DDRB = 0x81;
    Led::output();
    CHECK_EQ("output() sets only bit 5 of DDRB", DDRB, 0xA1);
    PORTB = 0x0F;
    Led::high();
    CHECK_EQ("high() sets only bit 5", PORTB, 0x2F);
    Led::high();
    CHECK_EQ("high() twice changes nothing", PORTB, 0x2F);
    PORTB = 0xFF;
    Led::low();
    CHECK_EQ("low() clears only bit 5", PORTB, 0xDF);
    Led::toggle();
    CHECK_EQ("toggle() turns it on", PORTB, 0xFF);
    Pin<0>::toggle();
    CHECK_EQ("toggle() works for bit 0", PORTB, 0xFE);
    PINB = 0x20;
    CHECK("read() sees a high pin", Led::read());
    PINB = 0xDF;
    CHECK("read() sees a low pin", !Led::read());
    return test_done();
}
