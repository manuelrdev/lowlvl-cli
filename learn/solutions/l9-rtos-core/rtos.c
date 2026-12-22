#include "rtos.h"
#include <stddef.h>

int rtos_next(const kernel *k) {
    for (int t = 0; t < RTOS_TASKS; t++) {
        if (k->tasks[t].state == READY) {
            return t;
        }
    }
    return RTOS_IDLE;
}

void rtos_sleep(kernel *k, int task, uint16_t ticks) {
    if (ticks > 0) {
        k->tasks[task].state = SLEEPING;
        k->tasks[task].ticks = ticks;
    }
}

void rtos_tick(kernel *k) {
    for (int t = 0; t < RTOS_TASKS; t++) {
        if (k->tasks[t].state == SLEEPING && --k->tasks[t].ticks == 0) {
            k->tasks[t].state = READY;
        }
    }
}

bool sem_take(kernel *k, semaphore *s, int task) {
    if (s->count > 0) {
        s->count--;
        return true;
    }
    k->tasks[task].state = WAITING;
    k->tasks[task].waits_for = s;
    return false;
}

void sem_give(kernel *k, semaphore *s) {
    for (int t = 0; t < RTOS_TASKS; t++) {
        if (k->tasks[t].state == WAITING && k->tasks[t].waits_for == s) {
            k->tasks[t].state = READY;
            k->tasks[t].waits_for = NULL;
            return;
        }
    }
    s->count++;
}
