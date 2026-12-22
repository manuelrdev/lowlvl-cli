#include "pointers.h"

void swap(uint8_t *a, uint8_t *b) {
    uint8_t old = *a;
    *a = *b;
    *b = old;
}

uint32_t sum(const uint16_t *first, const uint16_t *end) {
    uint32_t total = 0;
    for (const uint16_t *p = first; p != end; p++) {
        total += *p;
    }
    return total;
}

const int16_t *find(const int16_t *values, size_t n, int16_t wanted) {
    for (size_t i = 0; i < n; i++) {
        if (values[i] == wanted) {
            return &values[i];
        }
    }
    return NULL;
}

void min_max(const int16_t *values, size_t n, int16_t *min, int16_t *max) {
    int16_t lo = values[0], hi = values[0];
    for (size_t i = 1; i < n; i++) {
        if (values[i] < lo) lo = values[i];
        if (values[i] > hi) hi = values[i];
    }
    if (min) *min = lo;
    if (max) *max = hi;
}
