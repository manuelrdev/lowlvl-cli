#include "health.h"
#include <avr/io.h>
#include <avr/wdt.h>

static uint8_t reports;

bool health_boot(void) {
    bool by_watchdog = MCUSR & _BV(WDRF);
    MCUSR = 0;
    wdt_disable();
    return by_watchdog;
}

void health_start(void) {
    reports = 0;
    wdt_enable(WDTO_250MS);
}

void health_report(uint8_t task) {
    reports |= (uint8_t)(1 << task);
}

void health_check(void) {
    if (reports == 0x07) {
        reports = 0;
        wdt_reset();
    }
}
