#pragma once
#include <stdint.h>

enum class Polarity : uint8_t { ActiveHigh, ActiveLow };

class Output {
public:
    Output(volatile uint8_t &port, uint8_t bit, Polarity polarity)
        : port_(port), bit_(bit), polarity_(polarity) {
        off();
    }

    void on() { set(true); }
    void off() { set(false); }
    bool is_on() const {
        return (((port_ >> bit_) & 1) != 0) != (polarity_ == Polarity::ActiveLow);
    }

private:
    void set(bool on) {
        const uint8_t m = static_cast<uint8_t>(1u << bit_);
        if (on != (polarity_ == Polarity::ActiveLow)) port_ = static_cast<uint8_t>(port_ | m);
        else port_ = static_cast<uint8_t>(port_ & ~m);
    }

    volatile uint8_t &port_;
    uint8_t bit_;
    Polarity polarity_;
};
