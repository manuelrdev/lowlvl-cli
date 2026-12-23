#include "events.h"

void events_reset(void) {
    /* TODO */
}

void event_subscribe(uint8_t id, event_handler handler) {
    (void)id; (void)handler; /* TODO */
}

bool event_post(uint8_t id, uint16_t data) {
    (void)id; (void)data;
    return false; /* TODO */
}

bool event_dispatch(void) {
    return false; /* TODO */
}

uint16_t events_lost(void) {
    return 0; /* TODO */
}

bool event_after(uint8_t id, uint16_t ms, bool repeat) {
    (void)id; (void)ms; (void)repeat;
    return false; /* TODO */
}

void event_tick(void) {
    /* TODO */
}
