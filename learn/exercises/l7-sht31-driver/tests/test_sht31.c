#include "lowlvl_test.h"
#include "bus.h"
#include "crc.h"
#include "sht31.h"

static uint16_t st, srh;
static int waited, started, unplugged, flip_byte = -1, wrong_command, reads;

bool bus_write(uint8_t address, const uint8_t *data, size_t n) {
    if (address != 0x44 || unplugged) return false;
    started = n == 2 && data[0] == 0x24 && data[1] == 0x00;
    wrong_command += !started;
    waited = 0;
    return true;
}
bool bus_read(uint8_t address, uint8_t *data, size_t n) {
    reads++;
    if (address != 0x44 || unplugged || !started || waited < 15) return false;
    uint8_t d[6] = {(uint8_t)(st >> 8), (uint8_t)st, 0, (uint8_t)(srh >> 8), (uint8_t)srh, 0};
    d[2] = crc8(d, 2);
    d[5] = crc8(d + 3, 2);
    if (flip_byte >= 0) d[flip_byte] ^= 0x04;
    for (size_t i = 0; i < n; i++) data[i] = i < 6 ? d[i] : 0xFF;
    return true;
}
void wait_ms(uint16_t ms) { waited += ms; }

static sht31_reading r;
static int read_as(uint16_t t, uint16_t h) {
    st = t; srh = h;
    r.centi_c = 111; r.centi_percent = 222;
    return sht31_read(&r);
}

int main(void) {
    CHECK_EQ("a good answer gives SHT31_OK", read_as(0x6666, 0x8000), SHT31_OK);
    CHECK_EQ("the command was 24 00", wrong_command, 0);
    CHECK_EQ("St = 0x6666 is 25.00 C", r.centi_c, 2500);
    CHECK_EQ("Srh = 0x8000 is 50.00 %", r.centi_percent, 5000);
    read_as(0, 0);
    CHECK_EQ("St = 0 is -45.00 C", r.centi_c, -4500);
    CHECK_EQ("Srh = 0 is 0 %", r.centi_percent, 0);
    read_as(0xFFFF, 0xFFFF);
    CHECK_EQ("St = 0xFFFF is 130.00 C", r.centi_c, 13000);
    CHECK_EQ("Srh = 0xFFFF is 100.00 %", r.centi_percent, 10000);
    read_as(20000, 20001);
    CHECK_EQ("St = 20000 is 8.41 C (8.4066 rounded)", r.centi_c, 841);
    CHECK_EQ("Srh = 20001 is 30.52 % (30.5196 rounded)", r.centi_percent, 3052);

    int missed = 0, changed = 0;
    for (flip_byte = 0; flip_byte < 6; flip_byte++) {
        missed += read_as(0x6666, 0x8000) != SHT31_BAD_CRC;
        changed += r.centi_c != 111 || r.centi_percent != 222;
    }
    CHECK_EQ("damaged answers that were not noticed", missed, 0);
    CHECK_EQ("results changed by a damaged answer", changed, 0);
    flip_byte = -1;
    unplugged = 1;
    reads = 0;
    CHECK_EQ("without a sensor: SHT31_NO_ANSWER", read_as(1, 1), SHT31_NO_ANSWER);
    CHECK_EQ("no read after a failed write", reads, 0);
    CHECK("and the result is unchanged", r.centi_c == 111 && r.centi_percent == 222);
    return test_done();
}
