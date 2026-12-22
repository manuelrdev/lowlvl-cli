#include "lowlvl_test.h"
#include "bugs.h"

int main(void) {
    CHECK_EQ("20 degrees is not boiling", is_boiling(20), 0);
    CHECK_EQ("100 degrees is boiling", is_boiling(100), 1);
    CHECK_STR("mode 0", mode_name(0), "off");
    CHECK_STR("mode 1", mode_name(1), "on");
    CHECK_STR("mode 7", mode_name(7), "error");
    const int v[] = {3, 9, 4};
    CHECK_EQ("average of 3, 9, 4", average(v, 3), 5);
    const int w[] = {1, 1, 1, 1};
    CHECK_EQ("average of 1, 1, 1, 1", average(w, 4), 1);
    CHECK_EQ("largest of 3, 9, 4", largest(v, 3), 9);
    const int m[] = {-5, -2, -8};
    CHECK_EQ("largest of -5, -2, -8", largest(m, 3), -2);
    return test_done();
}
