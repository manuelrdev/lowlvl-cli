#ifndef PROBE_H
#define PROBE_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* The driver does not know the bus. It gets one function and a context. */
typedef bool (*probe_read_fn)(void *ctx, uint8_t reg, uint8_t *data, size_t n);

typedef enum { PROBE_OK, PROBE_NO_ANSWER, PROBE_WRONG_CHIP, PROBE_NOT_READY } probe_status;

typedef struct {
    probe_read_fn read;
    void *ctx;
    int16_t offset; /* added to each value, in tenths */
} probe_t;

probe_status probe_init(probe_t *p, probe_read_fn read, void *ctx, int16_t offset);
probe_status probe_tenths(const probe_t *p, int16_t *tenths);

#endif
