#include "bme280.h"
#include "control.h"
#include "protocol.h"
#include "settings.h"
#include <avr/eeprom.h>
#include <avr/interrupt.h>
#include <avr/io.h>
#include <avr/wdt.h>
#include <stdlib.h>
#include <string.h>
#include <util/atomic.h>

/* ---- time ---- */

static volatile uint16_t ticks;

ISR(TIMER0_COMPA_vect) {
    ticks++;
}

static uint16_t now(void) {
    uint16_t t;
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        t = ticks;
    }
    return t;
}

/* ---- serial port ---- */

static volatile uint8_t fifo[64];
static volatile uint8_t head, tail;

ISR(USART_RX_vect) {
    uint8_t c = UDR0, next = (head + 1) & 63;
    if (next != tail) {
        fifo[head] = c;
        head = next;
    }
}

static bool serial_get(char *c) {
    if (head == tail) {
        return false;
    }
    *c = (char)fifo[tail];
    tail = (tail + 1) & 63;
    return true;
}

static void send(char *line) {
    protocol_seal(line);
    while (*line) {
        while (!(UCSR0A & _BV(UDRE0))) {}
        UDR0 = (uint8_t)*line++;
    }
}

/* ---- settings ---- */

uint8_t storage_read(uint8_t address) {
    return eeprom_read_byte((const uint8_t *)(uintptr_t)address);
}

void storage_write(uint8_t address, uint8_t value) {
    eeprom_update_byte((uint8_t *)(uintptr_t)address, value);
}

/* ---- commands ---- */

static control thermostat = {.setpoint = 220};

static char *number(char *p, const char *name, int16_t v) {
    strcpy(p, name);
    p += strlen(p);
    itoa(v, p, 10);
    return p + strlen(p);
}

static void command(const char *text) {
    char line[LINE_SIZE];
    if (!strcmp(text, "GET")) {
        char *p = number(line, "T=", thermostat.temperature);
        p = number(p, " S=", thermostat.setpoint);
        p = number(p, " H=", thermostat.heater);
        number(p, " E=", thermostat.fault);
    } else if (!strcmp(text, "HANG")) {
        for (;;) {}
    } else {
        char *end = NULL;
        long v = strncmp(text, "SET ", 4) ? 0 : strtol(text + 4, &end, 10);
        if (end && end != text + 4 && !*end && v >= 50 && v <= 300) {
            thermostat.setpoint = (int16_t)v;
            settings_save((int16_t)v);
            strcpy(line, "OK");
        } else {
            strcpy(line, "ERR");
        }
    }
    send(line);
}

int main(void) {
    bool by_watchdog = MCUSR & _BV(WDRF);
    MCUSR = 0;
    wdt_disable();

    DDRB |= _BV(PB0);

    TCCR0A = _BV(WGM01);
    TCCR0B = _BV(CS01) | _BV(CS00);
    OCR0A = 249; /* 1 ms */
    TIMSK0 = _BV(OCIE0A);

    UBRR0 = 8; /* 115200 baud */
    UCSR0B = _BV(RXEN0) | _BV(TXEN0) | _BV(RXCIE0);

    settings_load(&thermostat.setpoint);
    sei();
    wdt_enable(WDTO_250MS);

    char line[LINE_SIZE];
    strcpy(line, by_watchdog ? "BOOT W" : "BOOT P");
    send(line);

    receiver rx = {0};
    bool ready = false;
    uint16_t next = now();
    for (;;) {
        char c;
        while (serial_get(&c)) {
            if (protocol_receive(&rx, c)) {
                command(rx.text);
            }
        }
        if ((int16_t)(now() - next) >= 0) {
            next += 100;
            int16_t t = 0;
            if (!ready) {
                ready = bme280_init();
            }
            ready = ready && bme280_read(&t);
            control_step(&thermostat, ready, t);
            if (thermostat.heater) {
                PORTB |= _BV(PB0);
            } else {
                PORTB &= (uint8_t)~_BV(PB0);
            }
            wdt_reset();
        }
    }
}
