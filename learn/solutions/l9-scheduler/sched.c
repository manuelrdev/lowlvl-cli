#include "sched.h"

static int due(const task *t, uint16_t now) {
    return (int16_t)(uint16_t)(now - t->next) >= 0;
}

void sched_run(task *tasks, uint8_t count, uint16_t now) {
    for (uint8_t i = 0; i < count; i++) {
        task *t = &tasks[i];
        if (due(t, now)) {
            t->run();
            do {
                t->next = (uint16_t)(t->next + t->period);
            } while (due(t, now));
        }
    }
}
