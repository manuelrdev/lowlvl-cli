#include "lowlvl_test.h"
#include "ring.h"

int main(void) {
    static ring r;
    uint8_t b = 99;
    CHECK("an empty buffer gives nothing", !ring_get(&r, &b));
    CHECK_EQ("the byte stays unchanged then", b, 99);
    int stored = 0;
    for (int i = 1; i <= 7; i++) stored += ring_put(&r, (uint8_t)i);
    CHECK_EQ("bytes stored in an empty buffer", stored, 7);
    uint8_t head = r.head, tail = r.tail;
    CHECK("the eighth byte is refused", !ring_put(&r, 8));
    CHECK("a refused byte changes nothing", r.head == head && r.tail == tail);
    CHECK_EQ("ring_count() when full", ring_count(&r), 7);
    int wrong = 0;
    for (int i = 1; i <= 7; i++) {
        b = 0;
        wrong += !ring_get(&r, &b) || b != i;
    }
    CHECK_EQ("bytes missing or in the wrong order", wrong, 0);

    uint8_t in = 0, out = 0;
    int bad = 0, count = 0;
    for (int round = 0; round < 1000; round++) {
        int puts = round * 7 % 5, gets = round * 3 % 4;
        for (int i = 0; i < puts; i++) if (ring_put(&r, in)) { in++; count++; }
        bad += ring_count(&r) != count;
        for (int i = 0; i < gets; i++) if (ring_get(&r, &b)) { bad += b != out++; count--; }
        bad += ring_count(&r) != count;
    }
    CHECK_EQ("errors in 1000 rounds of putting and getting", bad, 0);

    head = r.head;
    ring_get(&r, &b);
    CHECK_EQ("ring_get() does not touch head", r.head, head);
    while (ring_get(&r, &b)) {}
    tail = r.tail;
    ring_put(&r, 1);
    CHECK_EQ("ring_put() does not touch tail", r.tail, tail);
    return test_done();
}
