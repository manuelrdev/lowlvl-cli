#include "protocol.h"
#include "crc8.h"
#include <string.h>

static char digit(uint8_t v) {
    return (char)(v < 10 ? '0' + v : 'A' + v - 10);
}

bool protocol_receive(receiver *r, char c) {
    if (c != '\n') {
        if (r->length < TEXT_MAX + 3) {
            r->text[r->length++] = c;
        } else {
            r->too_long = true;
        }
        return false;
    }
    uint8_t n = r->length;
    bool ok = !r->too_long && n >= 3;
    r->length = 0;
    r->too_long = false;
    if (!ok) {
        return false;
    }
    n = (uint8_t)(n - 3);
    uint8_t crc = crc8((const uint8_t *)r->text, n);
    ok = r->text[n] == '*' && r->text[n + 1] == digit(crc >> 4) && r->text[n + 2] == digit(crc & 15);
    r->text[n] = 0;
    return ok;
}

void protocol_seal(char *line) {
    uint8_t n = (uint8_t)strlen(line);
    uint8_t crc = crc8((const uint8_t *)line, n);
    line[n++] = '*';
    line[n++] = digit(crc >> 4);
    line[n++] = digit(crc & 15);
    line[n++] = '\n';
    line[n] = 0;
}
