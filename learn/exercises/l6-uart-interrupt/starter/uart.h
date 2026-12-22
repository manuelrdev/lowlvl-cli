#ifndef UART_H
#define UART_H
#include <stdbool.h>
#include <stdint.h>

void uart_init(void);
bool uart_write(uint8_t byte);
bool uart_read(uint8_t *byte);

#endif
