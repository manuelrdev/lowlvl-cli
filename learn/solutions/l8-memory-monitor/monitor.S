    .equ UART, 0x10000000
    .text

send_char:
    li   t0, UART
busy:
    lbu  t1, 5(t0)
    andi t1, t1, 0x20
    beqz t1, busy
    sb   a0, 0(t0)
    ret

    .globl print_hex
print_hex:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   s0, 8(sp)
    sw   s1, 4(sp)
    mv   s0, a0
    li   s1, 28
next_digit:
    srl  a0, s0, s1
    andi a0, a0, 15
    li   t0, 10
    blt  a0, t0, digit
    addi a0, a0, 'a' - 10 - '0'
digit:
    addi a0, a0, '0'
    call send_char
    addi s1, s1, -4
    bgez s1, next_digit
    lw   ra, 12(sp)
    lw   s0, 8(sp)
    lw   s1, 4(sp)
    addi sp, sp, 16
    ret

    .globl dump
dump:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   s0, 8(sp)
    sw   s1, 4(sp)
    sw   s2, 0(sp)
    mv   s0, a0
    mv   s1, a1
    li   s2, 0
next_word:
    beqz s1, finished
    lw   a0, 0(s0)
    add  s2, s2, a0
    call print_hex
    li   a0, 10
    call send_char
    addi s0, s0, 4
    addi s1, s1, -1
    j    next_word
finished:
    mv   a0, s2
    lw   ra, 12(sp)
    lw   s0, 8(sp)
    lw   s1, 4(sp)
    lw   s2, 0(sp)
    addi sp, sp, 16
    ret
