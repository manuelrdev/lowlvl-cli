#ifndef SPI_H
#define SPI_H
#include <stdint.h>

uint8_t spi_transfer(uint8_t out);
uint8_t spi_read_register(uint8_t reg);

#endif
