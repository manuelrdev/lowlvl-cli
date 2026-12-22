/* SPDX-License-Identifier: Apache-2.0
 * A tiny test runner for exercises: CHECK, CHECK_EQ, then return test_done(). */
#ifndef LOWLVL_TEST_H
#define LOWLVL_TEST_H
#include <stdio.h>
#include <string.h>

static int test_count, test_failed;

/* The name goes out before a crash can lose it. */
static inline void test_report(int ok, const char *name, const char *detail) {
    test_count++;
    if (ok) printf("@@ok %s\n", name);
    else { test_failed++; printf("@@fail %s @@ %s\n", name, detail); }
    fflush(stdout);
}
static inline void test_eq(const char *name, const char *expr, long long got, long long want) {
    char detail[256];
    snprintf(detail, sizeof detail, "%s is %lld (0x%llx), expected %lld (0x%llx)",
             expr, got, (unsigned long long)got, want, (unsigned long long)want);
    test_report(got == want, name, detail);
}
static inline int test_done(void) {
    printf("@@done %d\n", test_count);
    fflush(stdout);
    return test_failed != 0;
}
#define CHECK(name, cond) test_report(!!(cond), name, #cond " is false")
#define CHECK_EQ(name, expr, want) test_eq(name, #expr, (long long)(expr), (long long)(want))
#define CHECK_STR(name, expr, want) do { const char *g_ = (expr); char d_[256]; \
    snprintf(d_, sizeof d_, "%s is \"%s\", expected \"%s\"", #expr, g_, want); \
    test_report(strcmp(g_, want) == 0, name, d_); } while (0)
#endif
