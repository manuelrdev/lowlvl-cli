    .equ UART, 0x10000000
    .text

# uint32_t send_text(const char *text)
    .globl send_text
send_text:
    # TODO
    li   a0, 0
    ret

# uint32_t receive(void)
    .globl receive
receive:
    # TODO
    li   a0, 0
    ret
