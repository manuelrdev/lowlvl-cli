// SPDX-License-Identifier: Apache-2.0
// LiquidCrystal (HD44780, 4-bit) for the lowlvl-sim virtual HAL. It drives
// the pins exactly like the real library, so the simulated LCD decodes it.
#pragma once
#include "Arduino.h"

class LiquidCrystal : public Print {
  uint8_t rs_, en_, d_[4];
  uint8_t ctrl_ = 0x0C;
  void pulse() {
    digitalWrite(en_, LOW);
    delayMicroseconds(1);
    digitalWrite(en_, HIGH);
    delayMicroseconds(1);
    digitalWrite(en_, LOW);
    delayMicroseconds(40);
  }
  void nibble(uint8_t v) {
    for (int i = 0; i < 4; i++) digitalWrite(d_[i], (v >> i) & 1);
    pulse();
  }
  void send(uint8_t v, uint8_t mode) {
    digitalWrite(rs_, mode);
    nibble(v >> 4);
    nibble(v & 15);
  }
public:
  LiquidCrystal(uint8_t rs, uint8_t en, uint8_t d4, uint8_t d5, uint8_t d6, uint8_t d7)
      : rs_(rs), en_(en), d_{d4, d5, d6, d7} {}
  LiquidCrystal(uint8_t rs, uint8_t, uint8_t en, uint8_t d4, uint8_t d5, uint8_t d6, uint8_t d7)
      : rs_(rs), en_(en), d_{d4, d5, d6, d7} {}
  void begin(uint8_t = 16, uint8_t = 2) {
    pinMode(rs_, OUTPUT);
    pinMode(en_, OUTPUT);
    for (uint8_t p : d_) pinMode(p, OUTPUT);
    delay(50);
    digitalWrite(rs_, LOW);
    nibble(0x3);
    delayMicroseconds(4500);
    nibble(0x3);
    delayMicroseconds(4500);
    nibble(0x3);
    delayMicroseconds(150);
    nibble(0x2);
    command(0x28);
    command(ctrl_);
    clear();
    command(0x06);
  }
  void command(uint8_t c) { send(c, LOW); }
  void clear() { command(0x01); delayMicroseconds(2000); }
  void home() { command(0x02); delayMicroseconds(2000); }
  void setCursor(uint8_t col, uint8_t row) { command(0x80 | (col + (row ? 0x40 : 0))); }
  void display() { ctrl_ |= 0x04; command(ctrl_); }
  void noDisplay() { ctrl_ &= ~0x04; command(ctrl_); }
  void cursor() { ctrl_ |= 0x02; command(ctrl_); }
  void noCursor() { ctrl_ &= ~0x02; command(ctrl_); }
  void blink() { ctrl_ |= 0x01; command(ctrl_); }
  void noBlink() { ctrl_ &= ~0x01; command(ctrl_); }
  void createChar(uint8_t loc, uint8_t map[]) {
    command(0x40 | ((loc & 7) << 3));
    for (int i = 0; i < 8; i++) send(map[i], HIGH);
  }
  using Print::write;
  size_t write(uint8_t v) override { send(v, HIGH); return 1; }
};
