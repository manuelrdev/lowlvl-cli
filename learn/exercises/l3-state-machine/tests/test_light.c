#include "lowlvl_test.h"
#include "light.h"

int main(void) {
    CHECK_EQ("RED waits for a car", next_state(RED, true, false), RED);
    CHECK_EQ("RED waits for the time", next_state(RED, false, true), RED);
    CHECK_EQ("RED to GREEN", next_state(RED, true, true), GREEN);
    CHECK_EQ("GREEN stays until the time is up", next_state(GREEN, false, true), GREEN);
    CHECK_EQ("GREEN to YELLOW", next_state(GREEN, true, false), YELLOW);
    CHECK_EQ("YELLOW stays until the time is up", next_state(YELLOW, false, false), YELLOW);
    CHECK_EQ("YELLOW to RED", next_state(YELLOW, true, true), RED);
    volatile int broken = 3;
    CHECK_EQ("an invalid state goes to RED", next_state((light_state)broken, false, false), RED);
    CHECK_EQ("lamps in RED", lamps(RED), 1);
    CHECK_EQ("lamps in YELLOW", lamps(YELLOW), 2);
    CHECK_EQ("lamps in GREEN", lamps(GREEN), 4);
    return test_done();
}
