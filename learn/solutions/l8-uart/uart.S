    .equ UART, 0x10000000
    .text

    .globl send_text
send_text:
    li   t0, UART
    mv   t1, a0
next:
    lbu  t2, 0(t1)
    beqz t2, sent
busy:
    lbu  t3, 5(t0)
    andi t3, t3, 0x20
    beqz t3, busy
    sb   t2, 0(t0)
    addi t1, t1, 1
    j    next
sent:
    sub  a0, t1, a0
    ret

    .globl receive
receive:
    li   t0, UART
empty:
    lbu  t1, 5(t0)
    andi t1, t1, 1
    beqz t1, empty
    lbu  a0, 0(t0)
    ret
