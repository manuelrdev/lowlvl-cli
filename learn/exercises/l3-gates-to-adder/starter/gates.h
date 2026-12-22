#ifndef GATES_H
#define GATES_H
#include <stdint.h>

uint8_t mux2(uint8_t select, uint8_t a, uint8_t b);
uint8_t adder_sum(uint8_t a, uint8_t b, uint8_t carry);
uint8_t adder_carry(uint8_t a, uint8_t b, uint8_t carry);
uint8_t add4(uint8_t a, uint8_t b);

#endif
