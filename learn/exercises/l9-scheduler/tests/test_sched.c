#include "lowlvl_test.h"
#include "sched.h"

static int a, b;
static char order[8];
static void run_a(void) { a++; if (strlen(order) < 7) strcat(order, "a"); }
static void run_b(void) { b++; if (strlen(order) < 7) strcat(order, "b"); }

int main(void) {
    task t[] = {{run_a, 10, 0}, {run_b, 25, 0}};
    sched_run(t, 2, 0);
    CHECK_STR("both are due at 0, in table order", order, "ab");
    sched_run(t, 2, 0);
    sched_run(t, 2, 9);
    CHECK_EQ("nothing is due before 10 ms", a + b, 2);
    for (int now = 10; now <= 100; now++) sched_run(t, 2, (uint16_t)now);
    CHECK_EQ("runs of the 10 ms task from 0 to 100", a, 11);
    CHECK_EQ("runs of the 25 ms task from 0 to 100", b, 5);

    a = 0;
    sched_run(t, 2, 147);
    CHECK_EQ("after a delay of 47 ms the task runs once", a, 1);
    CHECK_EQ("and keeps its rhythm", t[0].next, 150);

    task w[] = {{run_a, 10, 65530}};
    a = 0;
    for (uint32_t now = 65520; now <= 65536 + 34; now++) sched_run(w, 1, (uint16_t)now);
    CHECK_EQ("runs from 65520 to 34, across the wrap-around", a, 5);
    CHECK_EQ("next time after it", w[0].next, 44);

    task l[] = {{run_a, 30000, 60000}};
    a = 0;
    for (uint32_t now = 59000; now < 59000 + 65536; now += 7) sched_run(l, 1, (uint16_t)now);
    CHECK_EQ("runs of a 30 s task in 65 s", a, 3);
    return test_done();
}
