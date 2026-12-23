#include "node.hpp"

Status Sht31::read_once(Reading &out) const {
    const uint8_t start[2] = {0x24, 0x00};
    uint8_t b[6];
    if (!bus_.write(bus_.ctx, address_, start, sizeof start)) return Status::NoAnswer;
    if (!bus_.read(bus_.ctx, address_, b, sizeof b)) return Status::NoAnswer;
    if (crc8(b, 2) != b[2] || crc8(b + 3, 2) != b[5]) return Status::BadCrc;
    const int32_t t = (b[0] << 8) | b[1];
    const int32_t h = (b[3] << 8) | b[4];
    out.tenths = static_cast<int16_t>(-450 + 1750 * t / 65535);
    out.percent = static_cast<uint8_t>(100 * h / 65535);
    return Status::Ok;
}

Status Sht31::read(Reading &out) const {
    const Status s = read_once(out);
    return s == Status::BadCrc ? read_once(out) : s;
}

Status mean_tenths(const Sht31 *sensors, size_t n, int16_t &out) {
    int32_t sum = 0;
    int32_t count = 0;
    for (size_t i = 0; i < n; i++) {
        Reading r;
        if (sensors[i].read(r) == Status::Ok) {
            sum += r.tenths;
            count++;
        }
    }
    if (count == 0) return Status::NoAnswer;
    out = static_cast<int16_t>(sum / count);
    return Status::Ok;
}
