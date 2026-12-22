# SPDX-License-Identifier: Apache-2.0
# Checks each RV32I instruction. a0 = 0 on success, else the failed check.
# a7 counts the checks. Built by build-rv32.sh.
    .macro expect reg, val
    addi a7, a7, 1
    li   t6, \val
    beq  \reg, t6, 1f
    mv   a0, a7
    ecall
1:
    .endm
    .macro taken op, a, b
    addi a7, a7, 1
    li t0, \a
    li t1, \b
    \op t0, t1, 1f
    mv a0, a7
    ecall
1:
    .endm
    .macro nottaken op, a, b
    addi a7, a7, 1
    li t0, \a
    li t1, \b
    \op t0, t1, 1f
    j 2f
1:  mv a0, a7
    ecall
2:
    .endm

    .section .init
    .globl _start
_start:
    li a7, 0
    li s0, 0x80000001
    li s1, 7
    # register-register
    add  t0, s0, s1;  expect t0, 0x80000008
    sub  t0, s1, s0;  expect t0, 0x80000006
    sll  t0, s1, s1;  expect t0, 896
    slt  t0, s0, s1;  expect t0, 1
    sltu t0, s0, s1;  expect t0, 0
    xor  t0, s0, s1;  expect t0, 0x80000006
    srl  t0, s0, s1;  expect t0, 0x01000000
    sra  t0, s0, s1;  expect t0, 0xff000000
    or   t0, s0, s1;  expect t0, 0x80000007
    and  t0, s0, s1;  expect t0, 1
    li   t1, 33                      # only the low 5 bits shift
    sll  t0, s1, t1;  expect t0, 14
    # register-immediate
    addi  t0, s1, -8;    expect t0, -1
    slti  t0, s0, -5;    expect t0, 1
    sltiu t0, s1, -1;    expect t0, 1
    xori  t0, s1, -1;    expect t0, -8
    ori   t0, s1, 0x700; expect t0, 0x707
    andi  t0, s0, -2;    expect t0, 0x80000000
    slli  t0, s1, 28;    expect t0, 0x70000000
    srli  t0, s0, 31;    expect t0, 1
    srai  t0, s0, 31;    expect t0, -1
    lui   t0, 0xabcde;   expect t0, 0xabcde000
    addi  zero, s1, 5;   expect zero, 0
    # memory: sign and zero extension, little endian
    la   s2, word
    lw   t0, 0(s2);  expect t0, 0x80f17f82
    lb   t0, 0(s2);  expect t0, -126
    lbu  t0, 0(s2);  expect t0, 130
    lb   t0, 1(s2);  expect t0, 127
    lh   t0, 2(s2);  expect t0, 0xffff80f1
    lhu  t0, 2(s2);  expect t0, 0x80f1
    la   s3, buf
    sw   s0, 0(s3)
    li   t1, 0x1234
    sh   t1, -2(s3)
    sb   t1, 3(s3)
    lw   t0, 0(s3);  expect t0, 0x34000001
    lhu  t0, -2(s3); expect t0, 0x1234
    # branches
    taken    beq, 5, 5
    nottaken beq, 5, 6
    taken    bne, 5, 6
    nottaken bne, 5, 5
    taken    blt, -1, 1
    nottaken blt, 1, -1
    taken    bge, 1, -1
    taken    bge, 3, 3
    nottaken bge, -1, 1
    taken    bltu, 1, -1
    nottaken bltu, -1, 1
    taken    bgeu, -1, 1
    nottaken bgeu, 1, -1
    # jumps, backward branch, auipc
    li   t0, 5
    li   t1, 0
3:  add  t1, t1, t0
    addi t0, t0, -1
    bnez t0, 3b
    expect t1, 15
    jal  ra, sub1
back: expect t2, 99
    la   t0, back
    sub  t0, s4, t0;  expect t0, 0
4:  auipc t0, 1
    la   t1, 4b
    sub  t0, t0, t1;  expect t0, 4096
    fence
    li   a0, 0
    ecall
sub1:
    mv   s4, ra
    li   t2, 99
    jalr zero, 0(ra)

    .data
    .balign 4
word: .word 0x80f17f82
    .word 0
buf: .word 0
