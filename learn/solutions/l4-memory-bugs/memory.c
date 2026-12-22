#include "memory.h"

void copy_name(char *out, size_t size, const char *name) {
    size_t i = 0;
    while (i + 1 < size && name[i] != 0) {
        out[i] = name[i];
        i++;
    }
    out[i] = 0;
}

void clear(uint8_t *buffer, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buffer[i] = 0;
    }
}

const char *status_text(int ok) {
    return ok ? "ok" : "error";
}

int last(const int *values, size_t n) {
    return n > 0 ? values[n - 1] : 0;
}
