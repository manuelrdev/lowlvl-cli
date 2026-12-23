#include "lowlvl_test.h"
#include "out.hpp"
#include "out_c.h"
#include <type_traits>

static volatile uint8_t port;

int main() {
    port = 0xA0;
    out_t led, relay;
    out_init(&led, &port, 0, false);
    out_init(&relay, &port, 1, true);
    CHECK_EQ("C: init switches both off (LED 0, relay 1)", port, 0xA2);
    out_set(&led, true);
    out_set(&relay, true);
    CHECK_EQ("C: both on, other bits unchanged", port, 0xA1);
    CHECK("C: is_on sees the active-low relay", out_is_on(&relay) && out_is_on(&led));
    out_set(&relay, false);
    CHECK_EQ("C: relay off, LED still on", port, 0xA3);
    CHECK("C: is_on sees that it is off", !out_is_on(&relay));

    port = 0x5C;
    Output lamp(port, 7, Polarity::ActiveHigh);
    Output valve(port, 0, Polarity::ActiveLow);
    CHECK_EQ("C++: the constructor switches off", port, 0x5D);
    lamp.on();
    valve.on();
    CHECK_EQ("C++: both on, other bits unchanged", port, 0xDC);
    const Output &view = valve;
    CHECK("C++: is_on works on a const object", view.is_on() && lamp.is_on());
    lamp.off();
    valve.off();
    CHECK_EQ("C++: both off", port, 0x5D);
    CHECK("C++: is_on sees that they are off", !lamp.is_on() && !valve.is_on());
    CHECK("the class is no larger than the structure", sizeof(Output) <= sizeof(out_t));
    CHECK("an integer does not become a Polarity by accident", (!std::is_convertible<int, Polarity>::value));
    CHECK("no hidden cost: no virtual functions, no destructor",
          !std::is_polymorphic<Output>::value && std::is_trivially_destructible<Output>::value);
    return test_done();
}
