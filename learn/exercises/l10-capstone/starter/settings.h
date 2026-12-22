#ifndef SETTINGS_H
#define SETTINGS_H
#include <stdbool.h>
#include <stdint.h>

#define SETTINGS_BYTES 8 /* two slots of 4 bytes, at addresses 0 and 4 */

bool settings_load(int16_t *setpoint);
void settings_save(int16_t setpoint);

/* Supplied by the program that uses this module: the EEPROM. */
uint8_t storage_read(uint8_t address);
void storage_write(uint8_t address, uint8_t value);

#endif
