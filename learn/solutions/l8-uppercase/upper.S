    .text
    .globl to_upper
to_upper:
    lbu  t0, 0(a0)
    beqz t0, done
    li   t1, 'a'
    bltu t0, t1, next
    li   t1, 'z'
    bgtu t0, t1, next
    addi t0, t0, -32
    sb   t0, 0(a0)
next:
    addi a0, a0, 1
    j    to_upper
done:
    ret
