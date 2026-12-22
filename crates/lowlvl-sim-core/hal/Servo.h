// SPDX-License-Identifier: Apache-2.0
// Servo for the lowlvl-sim virtual HAL: pulse widths go straight to the simulator.
#pragma once
#include "Arduino.h"

class Servo {
  int pin_ = -1, min_ = 544, max_ = 2400, us_ = 1500;
public:
  uint8_t attach(int pin, int lo = 544, int hi = 2400) {
    pin_ = pin;
    min_ = lo;
    max_ = hi;
    lowlvl_hal::send("M %d 1", pin);
    return 1;
  }
  void detach() {
    if (pin_ >= 0) lowlvl_hal::send("S %d 0", pin_);
    pin_ = -1;
  }
  bool attached() { return pin_ >= 0; }
  void write(int v) {
    if (v < 200) v = (int)map(constrain(v, 0, 180), 0, 180, min_, max_);
    writeMicroseconds(v);
  }
  void writeMicroseconds(int us) {
    us_ = constrain(us, min_, max_);
    if (pin_ >= 0) lowlvl_hal::send("S %d %d", pin_, us_);
  }
  int read() { return (int)map(us_, min_, max_, 0, 180); }
  int readMicroseconds() { return us_; }
};
