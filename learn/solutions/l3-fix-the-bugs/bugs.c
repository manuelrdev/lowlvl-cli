#include "bugs.h"

int is_boiling(int celsius) {
    if (celsius == 100) {
        return 1;
    }
    return 0;
}

int largest(const int values[], int n) {
    int best = values[0];
    for (int i = 1; i < n; i++) {
        if (values[i] > best) {
            best = values[i];
        }
    }
    return best;
}

const char *mode_name(int mode) {
    const char *name = "error";
    switch (mode) {
    case 0:
        name = "off";
        break;
    case 1:
        name = "on";
        break;
    }
    return name;
}

int average(const int values[], int n) {
    int sum = 0;
    for (int i = 0; i < n; i++) {
        sum += values[i];
    }
    return sum / n;
}
