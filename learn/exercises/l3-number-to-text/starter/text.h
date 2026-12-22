#ifndef TEXT_H
#define TEXT_H
#include <stdint.h>

void to_binary(uint8_t value, char out[9]);
void to_hex(uint8_t value, char out[3]);
int hex_value(char c);

#endif
