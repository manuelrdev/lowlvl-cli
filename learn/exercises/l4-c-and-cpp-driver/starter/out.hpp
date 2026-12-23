#pragma once
#include <stdint.h>

enum class Polarity : uint8_t { ActiveHigh, ActiveLow };

class Output {
public:
    // TODO: switch the output off
    Output(volatile uint8_t &port, uint8_t bit, Polarity polarity)
        : port_(port), bit_(bit), polarity_(polarity) {}

    void on() {}  // TODO
    void off() {} // TODO
    bool is_on() const { return port_ == bit_ && polarity_ == Polarity::ActiveLow; } // TODO

private:
    volatile uint8_t &port_;
    uint8_t bit_;
    Polarity polarity_;
};
