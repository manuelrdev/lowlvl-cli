#ifndef HEALTH_H
#define HEALTH_H
#include <stdbool.h>
#include <stdint.h>

bool health_boot(void);
void health_start(void);
void health_report(uint8_t task); /* 0, 1 or 2 */
void health_check(void);

#endif
