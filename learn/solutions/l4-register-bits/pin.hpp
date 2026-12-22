#pragma once
#include <avr/io.h>
#include <stdint.h>

template <uint8_t Bit>
struct Pin {
    static_assert(Bit < 8, "port B has bits 0 to 7");
    static constexpr uint8_t mask = 1u << Bit;

    static void output() { DDRB = DDRB | mask; }
    static void high() { PORTB = PORTB | mask; }
    static void low() { PORTB = PORTB & static_cast<uint8_t>(~mask); }
    static void toggle() { PORTB = PORTB ^ mask; }
    static bool read() { return (PINB & mask) != 0; }
};
