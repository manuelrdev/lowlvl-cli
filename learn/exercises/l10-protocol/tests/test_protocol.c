#include "lowlvl_test.h"
#include "protocol.h"

static struct { receiver r; uint8_t behind[8]; } box;
static char last[LINE_SIZE + 1];

/* Feeds a string and returns the number of valid lines. */
static int feed(const char *s) {
    int lines = 0;
    for (; *s; s++) {
        if (protocol_receive(&box.r, *s)) {
            lines++;
            snprintf(last, sizeof last, "%.*s", LINE_SIZE, box.r.text);
        }
    }
    return lines;
}

int main(void) {
    memset(box.behind, 0x5A, sizeof box.behind);
    CHECK_EQ("a valid line", feed("GET*1E\n"), 1);
    CHECK_STR("its text", last, "GET");
    CHECK_EQ("nothing before the newline", feed("SET 215*02"), 0);
    CHECK_EQ("the newline completes it", feed("\n"), 1);
    CHECK_STR("the text of the second line", last, "SET 215");
    CHECK_EQ("two lines at once", feed("GET*1E\nSET 180*FE\n"), 2);

    CHECK_EQ("a changed character", feed("SET 315*02\n"), 0);
    CHECK_EQ("a wrong first digit", feed("SET 215*12\n"), 0);
    CHECK_EQ("a wrong second digit", feed("SET 215*03\n"), 0);
    CHECK_EQ("no star", feed("GET+1E\n"), 0);
    CHECK_EQ("empty and short lines", feed("\n*\nA\n*F\n"), 0);
    CHECK_EQ("the next line works again", feed("GET*1E\n"), 1);

    CHECK_EQ("24 characters fit", feed("AAAAAAAAAAAAAAAAAAAAAAAA*B7\n"), 1);
    CHECK_STR("the longest text", last, "AAAAAAAAAAAAAAAAAAAAAAAA");
    CHECK_EQ("25 characters are too long", feed("AAAAAAAAAAAAAAAAAAAAAAAAA*24\n"), 0);
    CHECK_EQ("a command at the end of a long line does not count",
             feed("xxxxxxxxxxxxxxxxxxxxxxxxxxxGET*1E\n"), 0);
    CHECK_EQ("a full valid line with more behind it", feed("AAAAAAAAAAAAAAAAAAAAAAAA*B7xx\n"), 0);
    for (int i = 0; i < 600; i++) feed("x");
    CHECK_EQ("also after 600 characters", feed("GET*1E\n"), 0);
    CHECK_EQ("then a good line works", feed("GET*1E\n"), 1);
    int same = 1;
    for (int i = 0; i < 8; i++) same &= box.behind[i] == 0x5A;
    CHECK("the memory behind the receiver is unchanged", same);

    char line[LINE_SIZE] = "T=215 S=220 H=1 E=0";
    protocol_seal(line);
    CHECK_STR("protocol_seal()", line, "T=215 S=220 H=1 E=0*A9\n");
    char longest[LINE_SIZE] = "BBBBBBBBBBBBBBBBBBBBBBBB";
    protocol_seal(longest);
    CHECK_STR("protocol_seal() with 24 characters", longest, "BBBBBBBBBBBBBBBBBBBBBBBB*0F\n");
    char zero[LINE_SIZE] = "SET 54";
    protocol_seal(zero);
    CHECK_STR("a checksum below 0x10 has two digits", zero, "SET 54*06\n");
    return test_done();
}
