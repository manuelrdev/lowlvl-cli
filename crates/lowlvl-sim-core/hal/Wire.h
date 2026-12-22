// SPDX-License-Identifier: Apache-2.0
// Wire (I2C master) for the lowlvl-sim virtual HAL: each transaction is
// forwarded to the simulated I2C devices.
#pragma once
#include "Arduino.h"

class TwoWire : public Stream {
  uint8_t addr_ = 0;
  std::vector<uint8_t> tx_;
  std::deque<uint8_t> rx_;
public:
  void begin() {}
  void begin(int, int) {}
  void setClock(uint32_t) {}
  void beginTransmission(uint8_t a) {
    addr_ = a;
    tx_.clear();
  }
  uint8_t endTransmission(bool = true) {
    std::string h = lowlvl_hal::tohex(tx_.data(), tx_.size());
    int ack = atoi(lowlvl_hal::request('i', "IW %u %s", addr_, h.empty() ? "-" : h.c_str()).c_str());
    tx_.clear();
    return ack ? 0 : 2;
  }
  uint8_t requestFrom(uint8_t a, uint8_t n, bool = true) {
    rx_.clear();
    std::string r = lowlvl_hal::request('i', "IR %u %u", a, n);
    for (uint8_t b : lowlvl_hal::unhex(r.c_str())) rx_.push_back(b);
    return (uint8_t)rx_.size();
  }
  uint8_t requestFrom(int a, int n) { return requestFrom((uint8_t)a, (uint8_t)n); }
  using Print::write;
  size_t write(uint8_t b) override {
    tx_.push_back(b);
    return 1;
  }
  int available() override { return (int)rx_.size(); }
  int read() override {
    if (rx_.empty()) return -1;
    int b = rx_.front();
    rx_.pop_front();
    return b;
  }
  int peek() override { return rx_.empty() ? -1 : rx_.front(); }
};
inline TwoWire Wire;
