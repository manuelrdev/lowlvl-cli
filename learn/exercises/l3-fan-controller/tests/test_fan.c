#include "lowlvl_test.h"
#include "fan.h"

int main(void) {
    CHECK_EQ("raw 0 is -50.0 degrees", fan_tenths(0), -500);
    CHECK_EQ("raw 154 is 25.1 degrees", fan_tenths(154), 251);
    CHECK_EQ("raw 1023 does not overflow", fan_tenths(1023), 4495);
    CHECK_EQ("30.0 degrees switches on", fan_step(FAN_OFF, 300), FAN_ON);
    CHECK_EQ("29.9 degrees does not", fan_step(FAN_OFF, 299), FAN_OFF);
    CHECK_EQ("27.1 degrees keeps it running", fan_step(FAN_ON, 271), FAN_ON);
    CHECK_EQ("27.0 degrees switches off", fan_step(FAN_ON, 270), FAN_OFF);
    CHECK_EQ("-40.1 degrees is a broken sensor", fan_step(FAN_OFF, -401), FAN_FAULT);
    CHECK_EQ("-40.0 degrees is valid", fan_step(FAN_ON, -400), FAN_OFF);
    CHECK_EQ("125.1 degrees is a broken sensor", fan_step(FAN_ON, 1251), FAN_FAULT);
    CHECK_EQ("125.0 degrees is valid", fan_step(FAN_OFF, 1250), FAN_ON);
    CHECK_EQ("a valid 28.0 ends the fault, the fan keeps running", fan_step(FAN_FAULT, 280), FAN_ON);
    CHECK_EQ("a valid 20.0 ends the fault, the fan stops", fan_step(FAN_FAULT, 200), FAN_OFF);
    CHECK_EQ("off, button released", fan_pin(FAN_OFF, true), 0);
    CHECK_EQ("off, button held", fan_pin(FAN_OFF, false), 1);
    CHECK_EQ("on", fan_pin(FAN_ON, true), 1);
    CHECK_EQ("a fault runs the fan", fan_pin(FAN_FAULT, true), 1);
    return test_done();
}
