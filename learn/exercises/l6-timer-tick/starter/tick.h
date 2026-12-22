#ifndef TICK_H
#define TICK_H
#include <stdint.h>

void tick_init(void);
uint32_t tick_now(void); /* milliseconds since tick_init() */

#endif
