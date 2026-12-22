#ifndef SCHED_H
#define SCHED_H
#include <stdint.h>

typedef struct {
    void (*run)(void);
    uint16_t period; /* ms, 1 to 30000 */
    uint16_t next;   /* time of the next run */
} task;

void sched_run(task *tasks, uint8_t count, uint16_t now);

#endif
