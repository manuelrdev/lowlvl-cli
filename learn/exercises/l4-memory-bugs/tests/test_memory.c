#include "lowlvl_test.h"
#include "memory.h"
#include <stdlib.h>

int main(void) {
    char *name = malloc(6);
    copy_name(name, 6, "pump");
    CHECK_STR("a short name", name, "pump");
    copy_name(name, 6, "valve");
    CHECK_STR("a name that just fits", name, "valve");
    copy_name(name, 6, "thermostat");
    CHECK_STR("a long name is cut off", name, "therm");
    free(name);

    uint8_t *buffer = malloc(20);
    memset(buffer, 0xEE, 20);
    clear(buffer, 19);
    int left = 0;
    for (int i = 0; i < 19; i++) left += buffer[i] != 0;
    CHECK_EQ("bytes not cleared", left, 0);
    CHECK_EQ("the byte after them is unchanged", buffer[19], 0xEE);
    free(buffer);
    uint8_t *small = malloc(3);
    clear(small, 3);
    CHECK_EQ("a buffer of 3 bytes", small[0] + small[1] + small[2], 0);
    free(small);

    CHECK_STR("status 1", status_text(1), "ok");
    CHECK_STR("status 0", status_text(0), "error");

    int *values = malloc(3 * sizeof *values);
    values[0] = 4; values[1] = 5; values[2] = 6;
    CHECK_EQ("last of 4, 5, 6", last(values, 3), 6);
    CHECK_EQ("last of nothing", last(values, 0), 0);
    free(values);
    return test_done();
}
