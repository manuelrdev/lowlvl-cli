#include "lowlvl_test.h"
#include "pointers.h"

int main(void) {
    uint8_t a = 3, b = 200;
    swap(&a, &b);
    CHECK_EQ("swap: first value", a, 200);
    CHECK_EQ("swap: second value", b, 3);

    const uint16_t v[] = {60000, 60000, 5};
    CHECK_EQ("sum of 60000, 60000, 5", sum(v, v + 3), 120005);
    CHECK_EQ("sum of the last two", sum(v + 1, v + 3), 60005);
    CHECK_EQ("sum of an empty range", sum(v, v), 0);

    const int16_t w[] = {4, -7, 9, -7};
    CHECK("find returns the first match", find(w, 4, -7) == &w[1]);
    CHECK("find returns NULL without a match", find(w, 4, 5) == NULL);
    CHECK("find stays inside the n elements", find(w, 2, 9) == NULL);

    int16_t lo = 0, hi = 0;
    min_max(w, 4, &lo, &hi);
    CHECK_EQ("smallest", lo, -7);
    CHECK_EQ("largest", hi, 9);
    const int16_t below[] = {-3, -8};
    min_max(below, 2, NULL, &hi);
    CHECK_EQ("largest of -3 and -8, min is NULL", hi, -3);
    min_max(below, 2, &lo, NULL);
    CHECK_EQ("smallest of -3 and -8, max is NULL", lo, -8);
    return test_done();
}
