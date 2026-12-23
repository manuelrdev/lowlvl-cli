#pragma once
#include <stddef.h>
#include <stdint.h>

// The bus, C style: any board can provide these two functions.
struct Bus {
    bool (*write)(void *ctx, uint8_t address, const uint8_t *data, size_t n);
    bool (*read)(void *ctx, uint8_t address, uint8_t *data, size_t n);
    void *ctx;
};

enum class Status : uint8_t { Ok, NoAnswer, BadCrc };

struct Reading {
    int16_t tenths;  // tenths of a degree
    uint8_t percent; // relative humidity
};

class Sht31 {
public:
    constexpr Sht31(const Bus &bus, uint8_t address) : bus_(bus), address_(address) {}
    Status read(Reading &out) const;

private:
    Status read_once(Reading &out) const;
    const Bus &bus_;
    uint8_t address_;
};

constexpr uint8_t crc8(const uint8_t *data, size_t n) {
    (void)data;
    return static_cast<uint8_t>(n); // TODO
}

// Mean temperature of all sensors that answer.
Status mean_tenths(const Sht31 *sensors, size_t n, int16_t &out);
