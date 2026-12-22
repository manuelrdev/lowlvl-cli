#ifndef UART_H
#define UART_H
#include <stddef.h>
#include <stdint.h>

#define UART_NONE    (-1)
#define UART_FRAMING (-2)

/* s holds n samples, each 0 or 1 */
int uart_decode(const uint8_t *s, size_t n, size_t *pos);

#endif
