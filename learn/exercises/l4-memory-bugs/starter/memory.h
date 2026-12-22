#ifndef MEMORY_H
#define MEMORY_H
#include <stddef.h>
#include <stdint.h>

void copy_name(char *out, size_t size, const char *name);
void clear(uint8_t *buffer, size_t n);
const char *status_text(int ok);
int last(const int *values, size_t n);

#endif
