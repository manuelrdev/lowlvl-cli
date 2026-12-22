#include "rtos.h"
#include <stddef.h>

int rtos_next(const kernel *k) {
    (void)k;
    return RTOS_IDLE; /* TODO */
}

void rtos_sleep(kernel *k, int task, uint16_t ticks) {
    (void)k; (void)task; (void)ticks; /* TODO */
}

void rtos_tick(kernel *k) {
    (void)k; /* TODO */
}

bool sem_take(kernel *k, semaphore *s, int task) {
    (void)k; (void)s; (void)task;
    return false; /* TODO */
}

void sem_give(kernel *k, semaphore *s) {
    (void)k; (void)s; /* TODO */
}
