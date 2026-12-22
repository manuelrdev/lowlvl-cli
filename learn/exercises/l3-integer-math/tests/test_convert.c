#include "lowlvl_test.h"
#include "convert.h"

int main(void) {
    CHECK_EQ("no voltage", adc_to_mv(0), 0);
    CHECK_EQ("full scale", adc_to_mv(1023), 5000);
    CHECK_EQ("half scale", adc_to_mv(512), 2502);
    CHECK_EQ("rounds to the nearest (4.89 mV)", adc_to_mv(1), 5);
    CHECK_EQ("25.0 C", mv_to_decidegrees(750), 250);
    CHECK_EQ("0 C", mv_to_decidegrees(500), 0);
    CHECK_EQ("-10.0 C", mv_to_decidegrees(400), -100);
    CHECK_EQ("0 %", adc_to_percent(10), 0);
    CHECK_EQ("50 %", adc_to_percent(512), 50);
    CHECK_EQ("99 % just below full scale", adc_to_percent(1022), 99);
    CHECK_EQ("100 %", adc_to_percent(1023), 100);
    return test_done();
}
