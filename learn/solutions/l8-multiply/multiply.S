    .text
    .globl multiply
multiply:
    li   t0, 0
loop:
    beqz a1, done
    andi t1, a1, 1
    beqz t1, skip
    add  t0, t0, a0
skip:
    slli a0, a0, 1
    srli a1, a1, 1
    j    loop
done:
    mv   a0, t0
    ret
