// SPDX-License-Identifier: Apache-2.0
// Entry point of a lowlvl-sim virtual-HAL build: handshake, setup(), loop().
#include "Arduino.h"

int main() {
  setvbuf(stdout, nullptr, _IOFBF, 1 << 16);
  lowlvl_hal::send("H lowlvl-hal 1");
  lowlvl_hal::set_clock(strtoull(lowlvl_hal::wait('h').c_str(), nullptr, 10));
  setup();
  for (;;) {
    loop();
    Serial.flush();
    lowlvl_hal::sync();
  }
}
