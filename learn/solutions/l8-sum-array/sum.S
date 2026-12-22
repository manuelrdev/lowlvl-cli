    .text
    .globl sum_array
sum_array:
    li   t0, 0
loop:
    beqz a1, done
    lw   t1, 0(a0)
    add  t0, t0, t1
    addi a0, a0, 4
    addi a1, a1, -1
    j    loop
done:
    mv   a0, t0
    ret
