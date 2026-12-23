    .equ UART, 0x10000000
    .text

# send_char: sends the byte in a0. Destroys t0 and t1.
send_char:
    li   t0, UART
busy:
    lbu  t1, 5(t0)
    andi t1, t1, 0x20
    beqz t1, busy
    sb   a0, 0(t0)
    ret

# void print_hex(uint32_t value)      a0 = value
    .globl print_hex
print_hex:
    # TODO
    ret

# uint32_t dump(const uint32_t *words, uint32_t count)      a0, a1
    .globl dump
dump:
    # TODO
    ret
