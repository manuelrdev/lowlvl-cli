#ifndef EVENTS_H
#define EVENTS_H
#include <stdbool.h>
#include <stdint.h>

#define EVENT_IDS 8    /* ids 0 to 7 */
#define EVENT_QUEUE 8  /* the queue holds exactly 8 events */
#define EVENT_TIMERS 4

typedef void (*event_handler)(uint8_t id, uint16_t data);

void events_reset(void);                                   /* empty, no handlers or timers */
void event_subscribe(uint8_t id, event_handler handler);
bool event_post(uint8_t id, uint16_t data);                /* called by interrupts */
bool event_dispatch(void);                                 /* called by the main loop */
uint16_t events_lost(void);

/* Posts `id` (data 0) after `ms` milliseconds; again and again if `repeat`.
 * Returns false if all timers are in use. ms = 0 counts as 1. */
bool event_after(uint8_t id, uint16_t ms, bool repeat);
void event_tick(void);                                     /* called every 1 ms */

#endif
