    .text
    .globl apply
apply:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   s0, 8(sp)
    sw   s1, 4(sp)
    sw   s2, 0(sp)
    mv   s0, a0
    mv   s1, a1
    mv   s2, a2
loop:
    beqz s1, done
    lw   a0, 0(s0)
    jalr s2
    sw   a0, 0(s0)
    addi s0, s0, 4
    addi s1, s1, -1
    j    loop
done:
    lw   ra, 12(sp)
    lw   s0, 8(sp)
    lw   s1, 4(sp)
    lw   s2, 0(sp)
    addi sp, sp, 16
    ret
