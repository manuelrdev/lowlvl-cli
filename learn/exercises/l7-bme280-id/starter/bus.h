#ifndef BUS_H
#define BUS_H
#include <stdint.h>

void spi_init(void);
void i2c_init(void);
uint8_t spi_read_reg(uint8_t reg);
uint8_t i2c_read_reg(uint8_t address, uint8_t reg);

#endif
