#ifndef RTOS_H
#define RTOS_H
#include <stdbool.h>
#include <stdint.h>

#define RTOS_TASKS 4
#define RTOS_IDLE  (-1)

typedef struct { uint8_t count; } semaphore;

typedef enum { READY, SLEEPING, WAITING } task_state;

typedef struct {
    task_state state;
    uint16_t ticks;             /* left to sleep */
    const semaphore *waits_for; /* NULL if not WAITING */
} task;

typedef struct { task tasks[RTOS_TASKS]; } kernel; /* all 0: every task is READY */

int rtos_next(const kernel *k);
void rtos_sleep(kernel *k, int task, uint16_t ticks);
void rtos_tick(kernel *k);
bool sem_take(kernel *k, semaphore *s, int task);
void sem_give(kernel *k, semaphore *s);

#endif
