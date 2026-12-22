#include "bugs.h"

/* 1 if the temperature is exactly 100, else 0 */
int is_boiling(int celsius) {
    if (celsius = 100) {
        return 1;
    }
    return 0;
}

/* the largest of n values, n is at least 1 */
int largest(const int values[], int n) {
    int best = values[0];
    for (int i = 1; i <= n; i++) {
        if (values[i] > best) {
            best = values[i];
        }
    }
    return best;
}

/* 0 is "off", 1 is "on", everything else is "error" */
const char *mode_name(int mode) {
    const char *name = "error";
    switch (mode) {
    case 0:
        name = "off";
    case 1:
        name = "on";
        break;
    }
    return name;
}

/* the average of n values, rounded toward zero */
int average(const int values[], int n) {
    int sum = 0;
    for (int i = 0; i < n; i++) {
        sum += values[i] / n;
    }
    return sum;
}
