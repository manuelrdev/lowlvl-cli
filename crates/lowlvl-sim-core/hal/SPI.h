// SPDX-License-Identifier: Apache-2.0
// SPI for the lowlvl-sim virtual HAL: bytes are logged by the simulator.
#pragma once
#include "Arduino.h"

#define MSBFIRST 1
#define LSBFIRST 0
#define SPI_MODE0 0
#define SPI_MODE1 1
#define SPI_MODE2 2
#define SPI_MODE3 3
struct SPISettings {
  SPISettings(uint32_t = 4000000, uint8_t = MSBFIRST, uint8_t = SPI_MODE0) {}
};
class SPIClass {
public:
  void begin() {}
  void end() {}
  void beginTransaction(SPISettings) {}
  void endTransaction() {}
  uint8_t transfer(uint8_t b) {
    lowlvl_hal::send("Z %02x", b);
    return 0xFF;
  }
  uint16_t transfer16(uint16_t w) {
    transfer((uint8_t)(w >> 8));
    transfer((uint8_t)w);
    return 0xFFFF;
  }
  void transfer(void *buf, size_t n) {
    uint8_t *p = (uint8_t *)buf;
    for (size_t i = 0; i < n; i++) p[i] = transfer(p[i]);
  }
};
inline SPIClass SPI;
