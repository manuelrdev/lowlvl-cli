#pragma once
#include <stdint.h>

// TODO: give the two levels the values 0 and 1
enum class Level : uint8_t { Low = 9, High = 9 };

void pin_write(uint8_t pin, Level level);

class Select {
public:
    explicit Select(uint8_t pin) : pin_(pin) { /* TODO: pin low */ }
    ~Select() { (void)pin_; /* TODO: pin high */ }
    // TODO: forbid copies

private:
    uint8_t pin_;
};

constexpr uint32_t baud_divider(uint32_t clock, uint32_t baud) {
    return clock / baud; // TODO
}
