#include "cpu.h"

bool cpu_step(cpu *c) {
    uint32_t i = load_word(c, c->pc);
    uint32_t opcode = i & 0x7F, rd = i >> 7 & 31, funct3 = i >> 12 & 7;
    uint32_t a = c->x[i >> 15 & 31], b = c->x[i >> 20 & 31], funct7 = i >> 25;
    uint32_t imm_i = (uint32_t)((int32_t)i >> 20);
    uint32_t imm_s = (uint32_t)((int32_t)(i & 0xFE000000) >> 20) | (i >> 7 & 0x1F);
    uint32_t imm_b = (uint32_t)((int32_t)(i & 0x80000000) >> 19) | (i << 4 & 0x800)
                   | (i >> 20 & 0x7E0) | (i >> 7 & 0x1E);
    uint32_t next = c->pc + 4, result = 0;
    bool write = true;

    if (opcode == 0x13 && funct3 == 0) {
        result = a + imm_i;
    } else if (opcode == 0x33 && funct3 == 0 && funct7 == 0x00) {
        result = a + b;
    } else if (opcode == 0x33 && funct3 == 0 && funct7 == 0x20) {
        result = a - b;
    } else if (opcode == 0x03 && funct3 == 2) {
        result = load_word(c, a + imm_i);
    } else if (opcode == 0x23 && funct3 == 2) {
        store_word(c, a + imm_s, b);
        write = false;
    } else if (opcode == 0x63 && funct3 == 0) {
        if (a == b) {
            next = c->pc + imm_b;
        }
        write = false;
    } else {
        return false;
    }
    if (write && rd != 0) {
        c->x[rd] = result;
    }
    c->pc = next;
    return true;
}
