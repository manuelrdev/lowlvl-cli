#include "lowlvl_test.h"
#include "rtos.h"

int main(void) {
    kernel k = {0};
    CHECK_EQ("all ready: task 0 runs", rtos_next(&k), 0);
    rtos_sleep(&k, 0, 2);
    CHECK_EQ("task 0 sleeps: task 1 runs", rtos_next(&k), 1);
    rtos_sleep(&k, 1, 1);
    rtos_sleep(&k, 2, 0);
    CHECK_EQ("0 ticks leave task 2 ready", rtos_next(&k), 2);
    rtos_sleep(&k, 2, 5);
    rtos_sleep(&k, 3, 300);
    CHECK_EQ("everybody sleeps", rtos_next(&k), RTOS_IDLE);
    rtos_tick(&k);
    CHECK_EQ("after 1 tick task 1 is ready", rtos_next(&k), 1);
    rtos_tick(&k);
    CHECK_EQ("after 2 ticks task 0 is ready", rtos_next(&k), 0);
    for (int i = 0; i < 297; i++) rtos_tick(&k);
    CHECK_EQ("task 3 still sleeps after 299 ticks", k.tasks[3].state, SLEEPING);
    rtos_tick(&k);
    CHECK_EQ("and is ready after 300", k.tasks[3].state, READY);

    kernel q = {0};
    semaphore data = {1}, other = {0};
    CHECK("the first take succeeds", sem_take(&q, &data, 3));
    CHECK_EQ("the count is 0 then", data.count, 0);
    CHECK("the second take has to wait", !sem_take(&q, &data, 2));
    CHECK("another task waits too", !sem_take(&q, &data, 1));
    CHECK("task 0 waits for the other semaphore", !sem_take(&q, &other, 0));
    CHECK_EQ("only task 3 is ready", rtos_next(&q), 3);
    for (int i = 0; i < 5; i++) rtos_tick(&q);
    CHECK_EQ("time does not wake a waiting task", rtos_next(&q), 3);
    sem_give(&q, &data);
    CHECK_EQ("give wakes the waiting task with the highest priority", rtos_next(&q), 1);
    CHECK_EQ("the token went to it", data.count, 0);
    CHECK_EQ("only one task was woken", q.tasks[2].state, WAITING);
    sem_give(&q, &data);
    CHECK_EQ("the next give wakes task 2", q.tasks[2].state, READY);
    sem_give(&q, &data);
    CHECK_EQ("without a waiting task the count grows", data.count, 1);
    CHECK_EQ("task 0 still waits for the other one", q.tasks[0].state, WAITING);
    sem_give(&q, &other);
    CHECK_EQ("now task 0 runs", rtos_next(&q), 0);
    return test_done();
}
