#include "uart.h"

int uart_decode(const uint8_t *s, size_t n, size_t *pos) {
    for (size_t i = *pos; i < n; i++) {
        if (s[i]) {
            continue;
        }
        if (i + 76 >= n) {
            break;
        }
        if (s[i + 4]) { /* a disturbance */
            i += 4;
            continue;
        }
        int byte = 0;
        for (int k = 0; k < 8; k++) {
            byte |= s[i + 12 + 8 * k] << k;
        }
        *pos = i + 77;
        return s[i + 76] ? byte : UART_FRAMING;
    }
    return UART_NONE;
}
