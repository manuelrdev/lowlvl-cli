// SPDX-License-Identifier: Apache-2.0
// Adafruit_NeoPixel for the lowlvl-sim virtual HAL: show() sends colors.
#pragma once
#include "Arduino.h"

#define NEO_GRB 0x52
#define NEO_RGB 0x06
#define NEO_KHZ800 0x0000
class Adafruit_NeoPixel {
  uint16_t n_;
  int pin_;
  uint8_t bright_ = 255;
  std::vector<uint32_t> px_;
public:
  Adafruit_NeoPixel(uint16_t n = 0, int pin = 6, int = NEO_GRB + NEO_KHZ800) : n_(n), pin_(pin), px_(n, 0) {}
  void begin() { pinMode(pin_, OUTPUT); }
  void updateLength(uint16_t n) { n_ = n; px_.assign(n, 0); }
  void setPin(int p) { pin_ = p; }
  void setBrightness(uint8_t b) { bright_ = b; }
  uint8_t getBrightness() const { return bright_; }
  uint16_t numPixels() const { return n_; }
  void clear() { std::fill(px_.begin(), px_.end(), 0u); }
  void fill(uint32_t c, uint16_t first = 0, uint16_t count = 0) {
    uint16_t end = count ? (uint16_t)min(n_, first + count) : n_;
    for (uint16_t i = first; i < end; i++) px_[i] = c;
  }
  void setPixelColor(uint16_t i, uint8_t r, uint8_t g, uint8_t b) { setPixelColor(i, Color(r, g, b)); }
  void setPixelColor(uint16_t i, uint32_t c) { if (i < n_) px_[i] = c; }
  uint32_t getPixelColor(uint16_t i) const { return i < n_ ? px_[i] : 0; }
  static uint32_t Color(uint8_t r, uint8_t g, uint8_t b) { return (uint32_t)r << 16 | (uint32_t)g << 8 | b; }
  static uint32_t ColorHSV(uint16_t hue, uint8_t sat = 255, uint8_t val = 255) {
    double h = hue / 65536.0 * 6.0, s = sat / 255.0, v = val / 255.0;
    int i = (int)h % 6;
    double f = h - floor(h), p = v * (1 - s), q = v * (1 - s * f), t = v * (1 - s * (1 - f));
    double r[] = {v, q, p, p, t, v}, g[] = {t, v, v, q, p, p}, b[] = {p, p, t, v, v, q};
    return Color((uint8_t)(r[i] * 255), (uint8_t)(g[i] * 255), (uint8_t)(b[i] * 255));
  }
  void show() {
    std::vector<uint8_t> bytes;
    for (uint32_t c : px_) {
      bytes.push_back((uint8_t)(((c >> 16) & 255) * bright_ / 255));
      bytes.push_back((uint8_t)(((c >> 8) & 255) * bright_ / 255));
      bytes.push_back((uint8_t)((c & 255) * bright_ / 255));
    }
    lowlvl_hal::send("N %d %s", pin_, bytes.empty() ? "-" : lowlvl_hal::tohex(bytes.data(), bytes.size()).c_str());
  }
};
