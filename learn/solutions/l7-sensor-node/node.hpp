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
    uint8_t crc = 0xFF;
    for (size_t i = 0; i < n; i++) {
        crc = static_cast<uint8_t>(crc ^ data[i]);
        for (int bit = 0; bit < 8; bit++) {
            crc = static_cast<uint8_t>((crc & 0x80) ? (crc << 1) ^ 0x31 : crc << 1);
        }
    }
    return crc;
}

// Mean temperature of all sensors that answer.
Status mean_tenths(const Sht31 *sensors, size_t n, int16_t &out);
