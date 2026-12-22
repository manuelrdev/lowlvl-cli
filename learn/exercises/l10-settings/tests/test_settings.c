#include "lowlvl_test.h"
#include "crc8.h"
#include "settings.h"

static uint8_t eeprom[SETTINGS_BYTES];
static int writes, outside, power = -1; /* writes until the power fails, -1: never */

uint8_t storage_read(uint8_t address) {
    if (address >= SETTINGS_BYTES) { outside++; return 0xFF; }
    return eeprom[address];
}
void storage_write(uint8_t address, uint8_t value) {
    if (address >= SETTINGS_BYTES) { outside++; return; }
    writes++;
    if (power == 0) return;
    if (power > 0 && --power == 0) { eeprom[address] = 0xFF; return; } /* erased, but not written */
    eeprom[address] = value;
}
static int load(void) {
    int16_t v = -999;
    return settings_load(&v) ? v : -9999;
}
static void slot(int s, uint8_t number, int16_t v) {
    uint8_t d[4] = {number, (uint8_t)v, (uint8_t)((uint16_t)v >> 8), 0};
    d[3] = crc8(d, 3);
    memcpy(eeprom + 4 * s, d, 4);
}

int main(void) {
    memset(eeprom, 0xFF, sizeof eeprom);
    int16_t untouched = 220;
    CHECK("a new EEPROM has no setting", !settings_load(&untouched));
    CHECK_EQ("the variable is unchanged", untouched, 220);
    settings_save(215);
    CHECK_EQ("save and load", load(), 215);
    settings_save(-40);
    CHECK_EQ("a negative value", load(), -40);
    settings_save(300);
    CHECK_EQ("a value above 255", load(), 300);

    writes = 0;
    settings_save(300);
    CHECK_EQ("writes for the same value", writes, 0);

    int wrong = 0;
    for (int i = 0; i < 600; i++) {
        settings_save((int16_t)(i - 100));
        wrong += load() != i - 100;
    }
    CHECK_EQ("wrong values in 600 saves", wrong, 0);

    slot(0, 7, 111); slot(1, 8, 222);
    CHECK_EQ("numbers 7 and 8", load(), 222);
    slot(0, 0, 111); slot(1, 255, 222);
    CHECK_EQ("numbers 0 and 255", load(), 111);
    slot(0, 9, 111); slot(1, 8, 222); eeprom[1] ^= 4;
    CHECK_EQ("the newest slot is damaged: the older one counts", load(), 222);
    settings_save(333);
    CHECK_EQ("saving then replaces the damaged slot", load(), 333);
    CHECK_EQ("and keeps the valid one", (int16_t)(eeprom[6] << 8 | eeprom[5]), 222);

    int lost = 0;
    for (int start = 0; start < 2; start++) {
        for (int cut = 1; cut <= 4; cut++) {
            memset(eeprom, 0xFF, sizeof eeprom);
            settings_save(180);
            if (start) settings_save(200);
            int before = load();
            power = cut;
            settings_save(250);
            power = -1;
            int after = load();
            lost += after != before && after != 250;
        }
    }
    CHECK_EQ("settings lost in 8 power cuts", lost, 0);
    CHECK_EQ("accesses outside the two slots", outside, 0);
    return test_done();
}
