#pragma once
#include <avr/io.h>
#include <stdint.h>

// One pin of port B, chosen when compiling: Pin<5> led;
template <uint8_t Bit>
struct Pin {
    static_assert(Bit < 8, "port B has bits 0 to 7");
    static constexpr uint8_t mask = 1u << Bit;

    static void output() { /* TODO: set the bit in DDRB */ }
    static void high() { /* TODO: set the bit in PORTB */ }
    static void low() { /* TODO: clear the bit in PORTB */ }
    static void toggle() { /* TODO: flip the bit in PORTB */ }
    static bool read() { return false; /* TODO: test the bit in PINB */ }
};
