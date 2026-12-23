#include "events.h"
#include <string.h>

typedef struct { uint8_t id; uint16_t data; } event_t;
typedef struct { uint8_t id; bool repeat; uint16_t period, left; } etimer_t;

static event_t queue[EVENT_QUEUE];
static uint8_t head, count;
static uint16_t lost;
static event_handler handlers[EVENT_IDS];
static etimer_t timers[EVENT_TIMERS]; /* in the order of their start */
static uint8_t running;

void events_reset(void) {
    head = count = running = 0;
    lost = 0;
    memset(handlers, 0, sizeof handlers);
}

void event_subscribe(uint8_t id, event_handler handler) {
    if (id < EVENT_IDS) handlers[id] = handler;
}

bool event_post(uint8_t id, uint16_t data) {
    if (id >= EVENT_IDS) return false;
    if (count == EVENT_QUEUE) {
        lost++;
        return false;
    }
    queue[(head + count) % EVENT_QUEUE] = (event_t){id, data};
    count++;
    return true;
}

bool event_dispatch(void) {
    if (count == 0) return false;
    event_t e = queue[head];
    head = (uint8_t)((head + 1) % EVENT_QUEUE);
    count--;
    if (handlers[e.id]) handlers[e.id](e.id, e.data);
    return true;
}

uint16_t events_lost(void) {
    return lost;
}

bool event_after(uint8_t id, uint16_t ms, bool repeat) {
    if (running == EVENT_TIMERS || id >= EVENT_IDS) return false;
    if (ms == 0) ms = 1;
    timers[running++] = (etimer_t){id, repeat, ms, ms};
    return true;
}

void event_tick(void) {
    uint8_t kept = 0;
    for (uint8_t i = 0; i < running; i++) {
        etimer_t t = timers[i];
        if (--t.left == 0) {
            event_post(t.id, 0);
            if (!t.repeat) continue;
            t.left = t.period;
        }
        timers[kept++] = t;
    }
    running = kept;
}
