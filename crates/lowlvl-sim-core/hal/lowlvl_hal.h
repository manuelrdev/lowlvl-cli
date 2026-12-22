// SPDX-License-Identifier: Apache-2.0
// lowlvl-sim virtual HAL: the Arduino API on the host. A sketch compiled
// against these headers talks to lowlvl-sim over stdin/stdout, one text
// line per event, so it runs in real (simulated) time on any board model.
// Header-only: every function is inline, so extra .cpp tabs link cleanly.
#pragma once
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include <math.h>
#include <ctype.h>
#include <algorithm>
#include <chrono>
#include <string>
#include <vector>
#include <deque>

#ifndef LOWLVL_LED
#define LOWLVL_LED 13
#endif
#ifndef LOWLVL_A0
#define LOWLVL_A0 14
#endif

typedef uint8_t byte;
typedef bool boolean;
typedef unsigned int word;

#define HIGH 0x1
#define LOW 0x0
#define INPUT 0x0
#define OUTPUT 0x1
#define INPUT_PULLUP 0x2
#define LED_BUILTIN LOWLVL_LED
#define CHANGE 1
#define FALLING 2
#define RISING 3
#define LSBFIRST 0
#define MSBFIRST 1
#define DEC 10
#define HEX 16
#define OCT 8
#define BIN 2
#define PI 3.1415926535897932384626433832795
#define HALF_PI 1.5707963267948966192313216916398
#define TWO_PI 6.283185307179586476925286766559
#define DEG_TO_RAD 0.017453292519943295769236907684886
#define RAD_TO_DEG 57.295779513082320876798154814105
#define F(s) (s)
#define PROGMEM
#define pgm_read_byte(p) (*(const uint8_t *)(p))
#define digitalPinToInterrupt(p) (p)

// XIAO / Nano-style D-pin names
static const uint8_t D0 = 0, D1 = 1, D2 = 2, D3 = 3, D4 = 4, D5 = 5, D6 = 6, D7 = 7,
                     D8 = 8, D9 = 9, D10 = 10, D11 = 11, D12 = 12, D13 = 13;
static const uint8_t A0 = LOWLVL_A0, A1 = LOWLVL_A0 + 1, A2 = LOWLVL_A0 + 2,
                     A3 = LOWLVL_A0 + 3, A4 = LOWLVL_A0 + 4, A5 = LOWLVL_A0 + 5,
                     A6 = LOWLVL_A0 + 6, A7 = LOWLVL_A0 + 7;

template <class T, class U> inline auto min(T a, U b) -> decltype(a < b ? a : b) { return a < b ? a : b; }
template <class T, class U> inline auto max(T a, U b) -> decltype(a > b ? a : b) { return a > b ? a : b; }
template <class T> inline T sq(T x) { return x * x; }
template <class T, class L, class H> inline T constrain(T x, L lo, H hi) { return x < lo ? lo : (x > hi ? hi : x); }
inline long map(long x, long in_min, long in_max, long out_min, long out_max) {
  if (in_max == in_min) return out_min;
  return (x - in_min) * (out_max - out_min) / (in_max - in_min) + out_min;
}
#define bit(b) (1UL << (b))
#define bitRead(v, b) (((v) >> (b)) & 0x01)
#define bitSet(v, b) ((v) |= (1UL << (b)))
#define bitClear(v, b) ((v) &= ~(1UL << (b)))
#define bitWrite(v, b, x) ((x) ? bitSet(v, b) : bitClear(v, b))
#define lowByte(w) ((uint8_t)((w) & 0xff))
#define highByte(w) ((uint8_t)((w) >> 8))

namespace lowlvl_hal {
inline uint64_t &synced_us() { static uint64_t v = 0; return v; }
inline std::chrono::steady_clock::time_point &synced_at() {
  static std::chrono::steady_clock::time_point t = std::chrono::steady_clock::now();
  return t;
}
inline std::deque<uint8_t> &serial_rx() { static std::deque<uint8_t> q; return q; }
inline std::vector<void (*)()> &isr() { static std::vector<void (*)()> v(64, nullptr); return v; }

inline uint64_t host_elapsed_us() {
  return (uint64_t)std::chrono::duration_cast<std::chrono::microseconds>(
             std::chrono::steady_clock::now() - synced_at()).count();
}
inline uint64_t now_us() { return synced_us() + host_elapsed_us(); }
inline void set_clock(uint64_t us) {
  synced_us() = us;
  synced_at() = std::chrono::steady_clock::now();
}

inline void send(const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  vfprintf(stdout, fmt, ap);
  va_end(ap);
  fputc('\n', stdout);
  fflush(stdout);
}

inline int hexval(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return 0;
}

inline std::vector<uint8_t> unhex(const char *s) {
  std::vector<uint8_t> out;
  while (s[0] && s[1] && s[0] != '\n' && s[0] != '\r') {
    out.push_back((uint8_t)(hexval(s[0]) << 4 | hexval(s[1])));
    s += 2;
  }
  return out;
}

inline std::string tohex(const uint8_t *b, size_t n) {
  static const char *d = "0123456789abcdef";
  std::string s;
  s.reserve(n * 2);
  for (size_t i = 0; i < n; i++) {
    s.push_back(d[b[i] >> 4]);
    s.push_back(d[b[i] & 15]);
  }
  return s;
}

/// Read stdin until the reply starting with `want`; serial bytes and
/// interrupt edges that arrive meanwhile are handled on the way.
inline std::string wait(char want) {
  static char line[8192];
  for (;;) {
    if (!fgets(line, sizeof line, stdin)) exit(0); // lowlvl-sim went away
    if (line[0] == 's' && line[1] == ' ') {
      for (uint8_t b : unhex(line + 2)) serial_rx().push_back(b);
    } else if (line[0] == 'x' && line[1] == ' ') {
      int pin = atoi(line + 2);
      if (pin >= 0 && pin < 64 && isr()[pin]) isr()[pin]();
    } else if (line[0] == want) {
      size_t n = strlen(line);
      while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
      return std::string(line[1] ? line + 2 : line + 1);
    }
  }
}

/// Serial output not sent yet. It goes out at a newline, when 256 bytes are
/// waiting, and before the sketch waits for anything.
inline std::string &tx() { static std::string s; return s; }
inline void flush_tx() {
  if (tx().empty()) return;
  std::string h = tohex((const uint8_t *)tx().data(), tx().size());
  tx().clear();
  send("T %s", h.c_str());
}

inline std::string request(char reply, const char *fmt, ...) {
  flush_tx();
  va_list ap;
  va_start(ap, fmt);
  vfprintf(stdout, fmt, ap);
  va_end(ap);
  fputc('\n', stdout);
  fflush(stdout);
  return wait(reply);
}

/// Let simulated time catch up (called from loop() and busy waits).
inline void sync() {
  set_clock(strtoull(request('y', "Y %llu", (unsigned long long)now_us()).c_str(), nullptr, 10));
}
} // namespace lowlvl_hal

inline unsigned long micros() { return (unsigned long)lowlvl_hal::now_us(); }
inline unsigned long millis() { return (unsigned long)(lowlvl_hal::now_us() / 1000); }
inline void delayMicroseconds(unsigned int us) {
  lowlvl_hal::set_clock(strtoull(lowlvl_hal::request('d', "D %u", us).c_str(), nullptr, 10));
}
inline void delay(unsigned long ms) {
  lowlvl_hal::set_clock(strtoull(lowlvl_hal::request('d', "D %lu", ms * 1000UL).c_str(), nullptr, 10));
}
inline void yield() { lowlvl_hal::sync(); }

inline void pinMode(uint8_t pin, uint8_t mode) { lowlvl_hal::send("M %u %u", pin, mode); }
inline void digitalWrite(uint8_t pin, uint8_t v) {
  lowlvl_hal::send("W %llu %u %u", (unsigned long long)lowlvl_hal::now_us(), pin, v ? 1 : 0);
}
inline int digitalRead(uint8_t pin) { return atoi(lowlvl_hal::request('r', "R %u", pin).c_str()); }
inline int analogRead(uint8_t pin) {
  if (pin < LOWLVL_A0) pin += LOWLVL_A0;
  return atoi(lowlvl_hal::request('a', "A %u", pin).c_str());
}
inline void analogWrite(uint8_t pin, int v) {
  lowlvl_hal::send("P %llu %u %d", (unsigned long long)lowlvl_hal::now_us(), pin, constrain(v, 0, 255));
}
inline void analogReadResolution(int) {}
inline void analogWriteResolution(int) {}
inline void tone(uint8_t pin, unsigned int hz, unsigned long ms = 0) { lowlvl_hal::send("F %u %u %lu", pin, hz, ms); }
inline void noTone(uint8_t pin) { lowlvl_hal::send("F %u 0 0", pin); }
inline void shiftOut(uint8_t data, uint8_t clock, uint8_t order, uint8_t v) {
  for (int i = 0; i < 8; i++) {
    digitalWrite(data, (v >> (order == LSBFIRST ? i : 7 - i)) & 1);
    digitalWrite(clock, HIGH);
    digitalWrite(clock, LOW);
  }
}
inline uint8_t shiftIn(uint8_t data, uint8_t clock, uint8_t order) {
  uint8_t v = 0;
  for (int i = 0; i < 8; i++) {
    digitalWrite(clock, HIGH);
    v |= digitalRead(data) << (order == LSBFIRST ? i : 7 - i);
    digitalWrite(clock, LOW);
  }
  return v;
}
inline unsigned long pulseIn(uint8_t pin, uint8_t state, unsigned long timeout = 1000000UL) {
  return strtoul(lowlvl_hal::request('u', "U %u %u %lu", pin, state, timeout).c_str(), nullptr, 10);
}
inline void attachInterrupt(uint8_t pin, void (*f)(), int mode) {
  if (pin < 64) lowlvl_hal::isr()[pin] = f;
  lowlvl_hal::send("X %u %d", pin, mode);
}
inline void detachInterrupt(uint8_t pin) {
  if (pin < 64) lowlvl_hal::isr()[pin] = nullptr;
  lowlvl_hal::send("X %u 0", pin);
}
inline void interrupts() {}
inline void noInterrupts() {}
inline long random(long hi) { return hi > 0 ? rand() % hi : 0; }
inline long random(long lo, long hi) { return hi > lo ? lo + rand() % (hi - lo) : lo; }
inline void randomSeed(unsigned long s) { srand((unsigned)s); }

// ------------------------------------------------------------------ String
class String {
public:
  std::string s;
  String() {}
  String(const char *c) : s(c ? c : "") {}
  String(const std::string &x) : s(x) {}
  String(char c) : s(1, c) {}
  String(int v, int base = DEC) : s(num((long)v, base)) {}
  String(unsigned v, int base = DEC) : s(unum((unsigned long)v, base)) {}
  String(long v, int base = DEC) : s(num(v, base)) {}
  String(unsigned long v, int base = DEC) : s(unum(v, base)) {}
  String(double v, int digits = 2) {
    char b[64];
    snprintf(b, sizeof b, "%.*f", digits, v);
    s = b;
  }
  static std::string unum(unsigned long v, int base) {
    if (base < 2 || base > 16) base = 10;
    if (!v) return "0";
    std::string r;
    while (v) {
      r.insert(r.begin(), "0123456789ABCDEF"[v % base]);
      v /= base;
    }
    return r;
  }
  static std::string num(long v, int base) {
    if (base == 10 && v < 0) return "-" + unum((unsigned long)(-v), 10);
    return unum((unsigned long)v, base);
  }
  unsigned int length() const { return (unsigned)s.size(); }
  const char *c_str() const { return s.c_str(); }
  char charAt(unsigned i) const { return i < s.size() ? s[i] : 0; }
  char operator[](unsigned i) const { return charAt(i); }
  String &operator+=(const String &o) { s += o.s; return *this; }
  String &operator+=(const char *o) { s += o; return *this; }
  String &operator+=(char c) { s += c; return *this; }
  bool concat(const String &o) { s += o.s; return true; }
  bool operator==(const String &o) const { return s == o.s; }
  bool operator==(const char *o) const { return s == o; }
  bool operator!=(const String &o) const { return s != o.s; }
  bool operator<(const String &o) const { return s < o.s; }
  bool equals(const String &o) const { return s == o.s; }
  bool equalsIgnoreCase(const String &o) const {
    if (s.size() != o.s.size()) return false;
    for (size_t i = 0; i < s.size(); i++)
      if (tolower((unsigned char)s[i]) != tolower((unsigned char)o.s[i])) return false;
    return true;
  }
  int indexOf(char c, unsigned from = 0) const {
    size_t i = s.find(c, from);
    return i == std::string::npos ? -1 : (int)i;
  }
  int indexOf(const String &x, unsigned from = 0) const {
    size_t i = s.find(x.s, from);
    return i == std::string::npos ? -1 : (int)i;
  }
  bool startsWith(const String &x) const { return s.compare(0, x.s.size(), x.s) == 0; }
  bool endsWith(const String &x) const {
    return s.size() >= x.s.size() && s.compare(s.size() - x.s.size(), x.s.size(), x.s) == 0;
  }
  String substring(unsigned from) const { return from < s.size() ? String(s.substr(from)) : String(); }
  String substring(unsigned from, unsigned to) const {
    if (from > to) { unsigned t = from; from = to; to = t; }
    return from < s.size() ? String(s.substr(from, to - from)) : String();
  }
  long toInt() const { return atol(s.c_str()); }
  float toFloat() const { return (float)atof(s.c_str()); }
  void trim() {
    size_t a = s.find_first_not_of(" \t\r\n");
    size_t b = s.find_last_not_of(" \t\r\n");
    s = a == std::string::npos ? "" : s.substr(a, b - a + 1);
  }
  void toUpperCase() { for (auto &c : s) c = (char)toupper((unsigned char)c); }
  void toLowerCase() { for (auto &c : s) c = (char)tolower((unsigned char)c); }
  void replace(const String &from, const String &to) {
    if (from.s.empty()) return;
    size_t i = 0;
    while ((i = s.find(from.s, i)) != std::string::npos) {
      s.replace(i, from.s.size(), to.s);
      i += to.s.size();
    }
  }
  void remove(unsigned i) { if (i < s.size()) s.erase(i); }
  void remove(unsigned i, unsigned n) { if (i < s.size()) s.erase(i, n); }
};
inline String operator+(const String &a, const String &b) { return String(a.s + b.s); }
inline String operator+(const String &a, const char *b) { return String(a.s + b); }
inline String operator+(const char *a, const String &b) { return String(std::string(a) + b.s); }
inline String operator+(const String &a, char b) { return String(a.s + b); }
inline String operator+(const String &a, int b) { return a + String(b); }
inline String operator+(const String &a, long b) { return a + String(b); }
inline String operator+(const String &a, unsigned long b) { return a + String(b); }
inline String operator+(const String &a, double b) { return a + String(b); }

// ------------------------------------------------------------------ Print / Stream
class Print {
public:
  virtual ~Print() {}
  virtual size_t write(uint8_t) = 0;
  virtual size_t write(const uint8_t *b, size_t n) {
    size_t k = 0;
    while (n--) k += write(*b++);
    return k;
  }
  size_t write(const char *s) { return s ? write((const uint8_t *)s, strlen(s)) : 0; }
  size_t print(const char *s) { return write(s); }
  size_t print(const String &s) { return write((const uint8_t *)s.c_str(), s.length()); }
  size_t print(char c) { return write((uint8_t)c); }
  size_t print(unsigned char v, int base = DEC) { return print(String((unsigned long)v, base)); }
  size_t print(int v, int base = DEC) { return print(String((long)v, base)); }
  size_t print(unsigned v, int base = DEC) { return print(String((unsigned long)v, base)); }
  size_t print(long v, int base = DEC) { return print(String(v, base)); }
  size_t print(unsigned long v, int base = DEC) { return print(String(v, base)); }
  size_t print(long long v, int base = DEC) { return print(String((long)v, base)); }
  size_t print(unsigned long long v, int base = DEC) { return print(String((unsigned long)v, base)); }
  size_t print(double v, int digits = 2) { return print(String(v, digits)); }
  size_t println() { return write("\r\n"); }
  template <class T> size_t println(const T &v) { size_t n = print(v); return n + println(); }
  template <class T> size_t println(const T &v, int f) { size_t n = print(v, f); return n + println(); }
  size_t printf(const char *fmt, ...) {
    char b[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(b, sizeof b, fmt, ap);
    va_end(ap);
    return n > 0 ? write((const uint8_t *)b, strlen(b)) : 0;
  }
};

class Stream : public Print {
public:
  unsigned long timeout_ms = 1000;
  virtual int available() = 0;
  virtual int read() = 0;
  virtual int peek() = 0;
  void setTimeout(unsigned long ms) { timeout_ms = ms; }
  int timedRead() {
    unsigned long start = millis();
    do {
      if (available()) return read();
      delay(1);
    } while (millis() - start < timeout_ms);
    return -1;
  }
  String readStringUntil(char t) {
    String r;
    int c;
    while ((c = timedRead()) >= 0 && c != t) r += (char)c;
    return r;
  }
  String readString() {
    String r;
    int c;
    while ((c = timedRead()) >= 0) r += (char)c;
    return r;
  }
  long parseInt() {
    int c;
    while ((c = timedRead()) >= 0 && !(c == '-' || (c >= '0' && c <= '9'))) {}
    if (c < 0) return 0;
    bool neg = c == '-';
    long v = neg ? 0 : c - '0';
    while (available() && peek() >= '0' && peek() <= '9') v = v * 10 + (read() - '0');
    return neg ? -v : v;
  }
  float parseFloat() { return readStringUntil('\n').toFloat(); }
};

class HardwareSerial : public Stream {
public:
  void begin(unsigned long baud, int = 0) { lowlvl_hal::send("B %lu", baud); }
  void end() {}
  operator bool() { return true; }
  void flush() { lowlvl_hal::flush_tx(); }
  using Print::write;
  size_t write(uint8_t b) override {
    lowlvl_hal::tx().push_back((char)b);
    if (b == '\n' || lowlvl_hal::tx().size() >= 256) flush();
    return 1;
  }
  int available() override {
    if (lowlvl_hal::serial_rx().empty()) lowlvl_hal::request('q', "Q");
    return (int)lowlvl_hal::serial_rx().size();
  }
  int read() override {
    if (lowlvl_hal::serial_rx().empty() && !available()) return -1;
    int b = lowlvl_hal::serial_rx().front();
    lowlvl_hal::serial_rx().pop_front();
    return b;
  }
  int peek() override {
    if (lowlvl_hal::serial_rx().empty() && !available()) return -1;
    return lowlvl_hal::serial_rx().front();
  }
};
inline HardwareSerial Serial;
typedef HardwareSerial USBCDC;

void setup();
void loop();

