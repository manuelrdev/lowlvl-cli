#ifndef PROTOCOL_H
#define PROTOCOL_H
#include <stdbool.h>
#include <stdint.h>

#define TEXT_MAX 24                 /* characters before the '*' */
#define LINE_SIZE (TEXT_MAX + 5)    /* text, '*', two digits, newline, 0 */

typedef struct {
    char text[LINE_SIZE];
    uint8_t length;
    bool too_long;
} receiver; /* all 0 at the start */

bool protocol_receive(receiver *r, char c);
void protocol_seal(char *line);

#endif
