#include "lowlvl_test.h"
#include "events.h"

static char seen[64];
static int length;
static void note(uint8_t id, uint16_t data) {
    if (length < 60) { seen[length++] = (char)('a' + id); seen[length++] = (char)('0' + data % 10); seen[length] = 0; }
}
static void chain(uint8_t id, uint16_t data) {
    note(id, data);
    if (data > 0) event_post(id, (uint16_t)(data - 1));
}
static const char *run(void) {
    length = 0; seen[0] = 0;
    for (int i = 0; i < 40 && event_dispatch(); i++) {}
    return seen;
}
static void ticks(int n) { while (n--) event_tick(); }

int main(void) {
    events_reset();
    event_subscribe(0, note); event_subscribe(1, note); event_subscribe(2, chain); event_subscribe(7, note);
    CHECK("nothing to do at first", !event_dispatch());
    event_post(1, 5); event_post(0, 6); event_post(7, 7);
    CHECK_STR("oldest first, with their data", run(), "b5a6h7");
    event_post(3, 1); event_post(0, 1);
    CHECK_STR("an event without a handler is skipped", run(), "a1");
    CHECK("an unknown id is refused", !event_post(8, 0));
    CHECK_EQ("and does not count as lost", events_lost(), 0);

    int accepted = 0;
    for (uint16_t i = 0; i < 10; i++) accepted += event_post(0, i);
    CHECK_EQ("8 events fit", accepted, 8);
    CHECK_EQ("2 are lost", events_lost(), 2);
    CHECK_STR("the first 8 survive", run(), "a0a1a2a3a4a5a6a7");
    for (uint16_t i = 0; i < 8; i++) event_post(0, i);
    event_subscribe(0, chain);
    CHECK("a handler can post into a queue that was full", event_dispatch() && event_dispatch());
    CHECK_EQ("because its own event is out already", events_lost(), 2);
    run();
    event_post(2, 3);
    CHECK_STR("a handler can post the next step", run(), "c3c2c1c0");

    event_subscribe(0, note);
    event_after(0, 3, false);
    ticks(2);
    CHECK_STR("a timer waits", run(), "");
    ticks(1);
    CHECK_STR("and fires after 3 ms", run(), "a0");
    ticks(9);
    CHECK_STR("only once", run(), "");
    event_after(1, 2, true);
    ticks(6);
    CHECK_STR("a repeating timer goes on", run(), "b0b0b0");

    events_reset();
    event_post(0, 1);
    CHECK_STR("reset forgets the handlers", run(), "");
    event_subscribe(0, note); event_subscribe(1, note); event_subscribe(7, note);
    CHECK_EQ("reset clears the lost events", events_lost(), 0);
    ticks(10);
    CHECK_STR("and stops the timers", run(), "");
    event_after(0, 1, false);
    event_after(7, 5, false);
    ticks(1); run();
    event_after(1, 4, false);
    ticks(4);
    CHECK_STR("same tick: in the order of their start", run(), "h0b0");
    accepted = 0;
    for (int i = 0; i < 6; i++) accepted += event_after(0, 0, true);
    CHECK_EQ("4 timers at most", accepted, 4);
    ticks(1);
    CHECK_STR("0 ms counts as 1", run(), "a0a0a0a0");
    ticks(3);
    CHECK_EQ("a full queue loses timer events", events_lost(), 4);
    run(); ticks(1);
    CHECK_STR("but the timers go on", run(), "a0a0a0a0");
    return test_done();
}
