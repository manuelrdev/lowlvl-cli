#include "lowlvl_test.h"
#include "control.h"

int main(void) {
    control c = {.setpoint = 220};
    control_step(&c, true, 216);
    CHECK("21.6: still off", !c.heater);
    control_step(&c, true, 215);
    CHECK("21.5: on", c.heater);
    CHECK_EQ("the temperature is stored", c.temperature, 215);
    control_step(&c, true, 224);
    CHECK("22.4: stays on", c.heater);
    control_step(&c, true, 225);
    CHECK("22.5: off", !c.heater);
    control_step(&c, true, 216);
    CHECK("21.6: stays off", !c.heater);

    control_step(&c, true, 100);
    control_step(&c, false, 999);
    control_step(&c, false, 999);
    CHECK("two bad measurements change nothing", c.heater && !c.fault && c.temperature == 100);
    control_step(&c, true, 101);
    control_step(&c, false, 0);
    control_step(&c, false, 0);
    CHECK("a good one in between starts the count again", c.heater && !c.fault);
    control_step(&c, false, 0);
    CHECK("the third in a row is a fault", c.fault);
    CHECK("and switches the heater off", !c.heater);
    CHECK_EQ("the last good temperature remains", c.temperature, 101);
    int on = 0;
    for (int i = 0; i < 600; i++) {
        control_step(&c, false, 0);
        on += c.heater || !c.fault;
    }
    CHECK_EQ("steps without a fault in one minute without a sensor", on, 0);
    control_step(&c, true, 100);
    CHECK("a good measurement clears the fault", !c.fault);
    CHECK("and is used at once", c.heater);

    for (int i = 0; i < 3; i++) control_step(&c, true, i % 2 ? 851 : -401);
    CHECK("impossible temperatures are bad measurements", c.fault && !c.heater);
    control_step(&c, true, -400);
    CHECK("-40.0 is possible", !c.fault && c.heater);
    control_step(&c, true, 850);
    CHECK("85.0 is possible", !c.fault && !c.heater);
    return test_done();
}
