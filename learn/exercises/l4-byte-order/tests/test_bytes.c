#include "lowlvl_test.h"
#include "bytes.h"

int main(void) {
    uint8_t b[2] = {0, 0};
    put_be16(b, 0x1234);
    CHECK_EQ("put_be16(0x1234): first byte", b[0], 0x12);
    CHECK_EQ("put_be16(0x1234): second byte", b[1], 0x34);
    const uint8_t v[] = {0xFF, 0xFE, 0x01, 0x02, 0x80};
    CHECK_EQ("get_be16 of FF FE", get_be16(v), 0xFFFE);
    CHECK_EQ("get_be16 at an odd address, FE 01", get_be16(v + 1), 0xFE01);
    CHECK_EQ("get_le16_signed of FE 01", get_le16_signed(v + 1), 0x01FE);
    CHECK_EQ("get_le16_signed of 02 80", get_le16_signed(v + 3), -32766);
    CHECK_EQ("get_be24 of FF FE 01", get_be24(v), 0xFFFE01);

    const uint8_t frame[] = {0xA5, 7, 0x38, 0xFF, 0x01, 0x8B, 0xCD};
    reading r = {1, 2, 3};
    CHECK("a frame with 6 bytes is refused", !parse_frame(frame, 6, &r));
    CHECK("a frame with the wrong first byte is refused", !parse_frame(frame + 1, 7 - 1, &r));
    uint8_t wrong[7];
    memcpy(wrong, frame, 7);
    wrong[0] = 0x5A;
    CHECK("0x5A is not a start byte", !parse_frame(wrong, 7, &r));
    CHECK("a refused frame leaves out unchanged", r.id == 1 && r.temperature == 2 && r.pressure == 3);
    CHECK("a good frame is accepted", parse_frame(frame, 7, &r));
    CHECK_EQ("id", r.id, 7);
    CHECK_EQ("temperature", r.temperature, -200);
    CHECK_EQ("pressure", r.pressure, 101325);
    return test_done();
}
