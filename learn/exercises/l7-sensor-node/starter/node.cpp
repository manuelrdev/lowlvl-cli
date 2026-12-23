#include "node.hpp"

Status Sht31::read_once(Reading &out) const {
    (void)out;
    (void)bus_;
    (void)address_;
    return Status::NoAnswer; // TODO
}

Status Sht31::read(Reading &out) const {
    return read_once(out); // TODO
}

Status mean_tenths(const Sht31 *sensors, size_t n, int16_t &out) {
    (void)sensors; (void)n; (void)out;
    return Status::NoAnswer; // TODO
}
