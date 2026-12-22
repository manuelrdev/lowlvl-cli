#pragma once
#include <stdint.h>

enum class Level : uint8_t { Low = 0, High = 1 };

void pin_write(uint8_t pin, Level level);

class Select {
public:
    explicit Select(uint8_t pin) : pin_(pin) { pin_write(pin_, Level::Low); }
    ~Select() { pin_write(pin_, Level::High); }
    Select(const Select &) = delete;
    Select &operator=(const Select &) = delete;

private:
    uint8_t pin_;
};

constexpr uint32_t baud_divider(uint32_t clock, uint32_t baud) {
    return (clock + 8 * baud) / (16 * baud) - 1;
}
