#include "bme280.h"
#include "control.h"
#include "protocol.h"
#include "settings.h"
#include <avr/io.h>

uint8_t storage_read(uint8_t address) {
    (void)address;
    return 0xFF; /* TODO: read the EEPROM */
}

void storage_write(uint8_t address, uint8_t value) {
    (void)address; (void)value; /* TODO: write the EEPROM */
}

int main(void) {
    for (;;) {
        /* TODO */
    }
}
