#include "protocol.h"
#include "crc8.h"

bool protocol_receive(receiver *r, char c) {
    (void)r; (void)c;
    return false; /* TODO */
}

void protocol_seal(char *line) {
    (void)line; /* TODO */
}
