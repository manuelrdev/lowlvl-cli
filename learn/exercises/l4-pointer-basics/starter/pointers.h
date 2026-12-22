#ifndef POINTERS_H
#define POINTERS_H
#include <stddef.h>
#include <stdint.h>

void swap(uint8_t *a, uint8_t *b);
uint32_t sum(const uint16_t *first, const uint16_t *end);
const int16_t *find(const int16_t *values, size_t n, int16_t wanted);
void min_max(const int16_t *values, size_t n, int16_t *min, int16_t *max);

#endif
